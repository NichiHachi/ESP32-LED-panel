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
pub const MIN_BITS: u8 = 2;
pub const MAX_BITS: u8 = 16;
/// Facteur de sous-échantillonnage : 1 = aucun, 32 = très destructeur.
pub const MIN_DOWNSAMPLE: usize = 1;
pub const MAX_DOWNSAMPLE: usize = 32;

/// Quantifie un sample sur `bits` bits (16 = inchangé).
///
/// On arrondit au palier le plus proche plutôt que de tronquer : la troncature
/// en complément à deux décalerait le signal vers les valeurs négatives (souffle
/// continu), ce qui n'est pas le grain « crush » recherché.
pub fn crush_sample(sample: i16, bits: u8) -> i16 {
    let bits = bits.clamp(MIN_BITS, MAX_BITS);
    if bits >= MAX_BITS {
        return sample;
    }
    // Pas de quantification : 2^(bits-1) paliers sur chaque demi-amplitude.
    let step = 32768i32 >> (bits - 1);
    let amplitude = sample as i32;
    let rounded = if amplitude >= 0 {
        (amplitude + step / 2) / step * step
    } else {
        (amplitude - step / 2) / step * step
    };
    rounded.clamp(i16::MIN as i32, i16::MAX as i32) as i16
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
    let mut held = Vec::new();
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
                bits_per_sample: 16,
                sample_format: SampleFormat::Int,
            };
            let file = File::create(dst).map_err(|e| format!("création du WAV impossible : {e}"))?;
            writer = Some(
                WavWriter::new(BufWriter::new(file), wav_spec)
                    .map_err(|e| format!("en-tête WAV impossible : {e}"))?,
            );
            held = vec![0i16; channels];
        }
        let mut samples = SampleBuffer::<i16>::new(decoded.capacity() as u64, *decoded.spec());
        samples.copy_interleaved_ref(decoded);
        let writer = writer.as_mut().expect("créé juste au-dessus");
        for chunk in samples.samples().chunks_exact(channels) {
            if frame % downsample as u64 == 0 {
                for (held, &sample) in held.iter_mut().zip(chunk) {
                    *held = crush_sample(sample, bits);
                }
            }
            for &sample in &held {
                writer.write_sample(sample).map_err(|e| format!("écriture WAV impossible : {e}"))?;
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
    fn seize_bits_ne_change_rien() {
        for sample in [i16::MIN, -12345, -1, 0, 1, 12345, i16::MAX] {
            assert_eq!(crush_sample(sample, 16), sample);
            assert_eq!(crush_sample(sample, 32), sample);
        }
    }

    #[test]
    fn quantification_arrondit_au_palier_le_plus_proche() {
        // 8 bits → un pas de 256 (2^16 / 2^8).
        assert_eq!(crush_sample(1000, 8), 1024);
        assert_eq!(crush_sample(-1000, 8), -1024);
        assert_eq!(crush_sample(100, 8), 0);
        assert_eq!(crush_sample(200, 8), 256);
        // Extrêmes bornés à l'intervalle i16.
        assert_eq!(crush_sample(i16::MIN, 8), i16::MIN);
        assert_eq!(crush_sample(i16::MAX, 8), i16::MAX);
    }

    #[test]
    fn reglages_hors_bornes_sont_ramenes_dans_l_intervalle() {
        assert_eq!(crush_sample(1000, 0), crush_sample(1000, MIN_BITS));
        assert_eq!(crush_sample(1000, 200), crush_sample(1000, MAX_BITS));
    }
}
