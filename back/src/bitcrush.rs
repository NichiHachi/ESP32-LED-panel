//! Effet bitcrush sur la bande son d'une vidéo (AAC/m4a → WAV).
//!
//! Deux réglages, exposés dans l'appli : la résolution (`bits`) et le
//! sous-échantillonnage (`downsample`). Le second maintient chaque échantillon
//! pendant `downsample` trames (*sample & hold*) : la durée et la hauteur du son
//! ne changent pas, seul le grain se dégrade progressivement.
//!
//! Le WAV produit conserve le format de la source (canaux et fréquence
//! d'échantillonnage), il peut donc remplacer directement la piste d'origine
//! dans le lecteur du navigateur.
//!
//! La quantification se fait en flottant (f64), de 4 à 64 bits. Jusqu'à 16 bits
//! le WAV est en entiers 16 bits (fichier compact) ; au-delà, en flottants 32 bits.
//! Un flottant 32 bits ne porte que 24 bits de précision : au-delà de 24 bits,
//! le son n'est plus modifié (la source AAC décodée l'est déjà à cette précision).

use hound::{SampleFormat, WavSpec, WavWriter};
use std::{
    fs::File,
    io::BufWriter,
    path::Path,
};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::DecoderOptions,
    errors::Error,
    formats::FormatOptions,
    io::MediaSourceStream,
    meta::MetadataOptions,
    probe::Hint,
};

/// Résolution minimale (grain très marqué) et maximale (aucune perte).
pub const MIN_BITS: u8 = 4;
pub const MAX_BITS: u8 = 64;
/// Au-delà, le WAV est écrit en flottants 32 bits.
const INT16_MAX_BITS: u8 = 16;
/// Précision d'un f32 (mantisse) : quantifier plus finement ne change rien.
const F32_PRECISION_BITS: u8 = 24;
/// Facteur de sous-échantillonnage : 1 = aucun, 32 = très destructeur.
pub const MIN_DOWNSAMPLE: usize = 1;
pub const MAX_DOWNSAMPLE: usize = 32;

/// Quantifie un sample (dans [-1, 1]) sur `bits` bits.
///
/// On arrondit au palier le plus proche plutôt que de tronquer : la troncature
/// décalerait le signal vers les valeurs négatives (souffle continu), ce qui
/// n'est pas le grain « crush » recherché.
pub fn crush_sample(sample: f32, bits: u8) -> f32 {
    let bits = bits.clamp(MIN_BITS, MAX_BITS);
    if bits > F32_PRECISION_BITS {
        return sample;
    }
    // 2^(bits-1) paliers sur chaque demi-amplitude.
    let step = (0.5f64).powi(bits as i32 - 1);
    ((sample as f64 / step).round() * step).clamp(-1.0, 1.0) as f32
}

/// Sample flottant → entier 16 bits (exact pour une quantification ≤ 16 bits).
fn to_i16(sample: f32) -> i16 {
    (sample as f64 * 32768.0).round().clamp(i16::MIN as f64, i16::MAX as f64) as i16
}

/// Décode `src` (m4a/AAC) et écrit dans `dst` un WAV bitcrushé.
///
/// Le décodage est fait paquet par paquet et l'écriture au fil de l'eau : une
/// longue bande son ne tient jamais entièrement en mémoire. `dst` peut rester
/// partiel si une erreur survient, l'appelant écrit donc dans un fichier
/// temporaire avant de le renommer.
pub fn render_m4a(src: &Path, dst: &Path, bits: u8, downsample: usize) -> Result<(), String> {
    let bits = bits.clamp(MIN_BITS, MAX_BITS);
    let downsample = downsample.clamp(MIN_DOWNSAMPLE, MAX_DOWNSAMPLE);

    let file = File::open(src).map_err(|e| format!("bande son introuvable : {e}"))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut format = symphonia::default::get_probe()
        .format(&Hint::new(), mss, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|e| format!("format audio non reconnu : {e}"))?
        .format;

    let track = format.default_track().ok_or("aucune piste audio")?;
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("codec audio non pris en charge : {e}"))?;

    // Le format exact (canaux, fréquence) n'est connu qu'après la première
    // trame décodée : le m4a ne l'annonce pas toujours dans ses métadonnées.
    let mut writer: Option<WavWriter<BufWriter<File>>> = None;
    let mut channels = 0usize;
    // Dernier échantillon conservé pour chaque canal (sample & hold).
    let mut held: Vec<f32> = Vec::new();
    let float_output = bits > INT16_MAX_BITS;
    let mut frame: u64 = 0;
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            // Fin normale du flux (le dernier paquet peut être incomplet).
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(Error::ResetRequired) => break,
            Err(e) => return Err(format!("lecture audio impossible : {e}")),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            // Une trame abîmée ne doit pas faire perdre toute la bande son.
            Err(Error::DecodeError(_)) | Err(Error::IoError(_)) => continue,
            Err(e) => return Err(format!("décodage audio impossible : {e}")),
        };
        if decoded.frames() == 0 {
            continue;
        }
        if writer.is_none() {
            let spec = *decoded.spec();
            channels = spec.channels.count();
            if channels == 0 {
                return Err("canaux audio invalides".into());
            }
            let wav_spec = WavSpec {
                channels: channels as u16,
                sample_rate: spec.rate,
                bits_per_sample: if float_output { 32 } else { 16 },
                sample_format: if float_output { SampleFormat::Float } else { SampleFormat::Int },
            };
            let file = File::create(dst).map_err(|e| format!("création du WAV impossible : {e}"))?;
            writer = Some(
                WavWriter::new(BufWriter::new(file), wav_spec)
                    .map_err(|e| format!("en-tête WAV impossible : {e}"))?,
            );
            held = vec![0.0; channels];
        }
        let mut samples = SampleBuffer::<f32>::new(decoded.capacity() as u64, *decoded.spec());
        samples.copy_interleaved_ref(decoded);
        let writer = writer.as_mut().expect("créé juste au-dessus");
        for chunk in samples.samples().chunks_exact(channels) {
            if frame % downsample as u64 == 0 {
                for (held, &sample) in held.iter_mut().zip(chunk) {
                    *held = crush_sample(sample, bits);
                }
            }
            for &sample in &held {
                let written = if float_output { writer.write_sample(sample) } else { writer.write_sample(to_i16(sample)) };
                written.map_err(|e| format!("écriture WAV impossible : {e}"))?;
            }
            frame += 1;
        }
    }
    let writer = writer.ok_or("bande son vide")?;
    writer.finalize().map_err(|e| format!("finalisation du WAV impossible : {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn au_dela_de_24_bits_rien_ne_change() {
        for sample in [-1.0f32, -0.123_456_7, 0.0, 1e-7, 0.987_654_3, 1.0] {
            for bits in [25, 32, 48, 64, 200] {
                assert_eq!(crush_sample(sample, bits), sample);
            }
        }
    }

    #[test]
    fn seize_bits_reste_exact_en_entiers() {
        for sample in [i16::MIN, -12345, -1, 0, 1, 12345, i16::MAX] {
            let x = sample as f32 / 32768.0;
            assert_eq!(to_i16(crush_sample(x, 16)), sample);
        }
    }

    #[test]
    fn quantification_arrondit_au_palier_le_plus_proche() {
        // 8 bits → un pas de 1/128 (256 en échelle 16 bits).
        let q = |v: i16| to_i16(crush_sample(v as f32 / 32768.0, 8));
        assert_eq!(q(1000), 1024);
        assert_eq!(q(-1000), -1024);
        assert_eq!(q(100), 0);
        assert_eq!(q(200), 256);
        assert_eq!(q(i16::MIN), i16::MIN);
        assert_eq!(q(i16::MAX), i16::MAX);
        // 4 bits : 8 paliers par demi-amplitude.
        assert_eq!(crush_sample(0.3, 4), 0.25);
        assert_eq!(crush_sample(-0.2, 4), -0.25);
        // 32 bits plus fin que 20 bits : l'erreur diminue avec la résolution.
        let x = 0.123_456_78f32;
        assert!((crush_sample(x, 20) - x).abs() <= (crush_sample(x, 12) - x).abs());
    }

    #[test]
    fn reglages_hors_bornes_sont_ramenes_dans_l_intervalle() {
        assert_eq!(crush_sample(0.3, 0), crush_sample(0.3, MIN_BITS));
        assert_eq!(crush_sample(0.3, 255), crush_sample(0.3, MAX_BITS));
    }
}
