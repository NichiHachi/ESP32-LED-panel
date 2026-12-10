//! Conversion d'un média pour un afficheur donné (taille annoncée + réglages).

use std::path::Path;

use crate::{
    media::decode_image,
    models::{Capabilities, Frame, MatrixConfig, RenderOptions, MAX_PALETTE_COLORS},
    processing::{fit, transform},
    state::RawFrame,
};

/// Convertit une frame RGB24 brute (`width × height × 3` octets) pour le
/// panneau : redimensionnement, réglages, puis rotation.
pub fn render_raw(raw: &[u8], width: usize, height: usize, options: &RenderOptions, caps: &Capabilities) -> Frame {
    // Une rotation de 90°/270° échange largeur et hauteur : on cadre l'image sur
    // la géométrie tournée pour retomber exactement sur la taille du panneau.
    let rotated = matches!(options.rotation_deg, 90 | 270);
    let (w, h) = if rotated {
        (caps.height, caps.width)
    } else {
        (caps.width, caps.height)
    };
    let matrix = MatrixConfig {
        width: w as i32,
        height: h as i32,
        max_palette_colors: MAX_PALETTE_COLORS,
    };
    let processing = options.to_processing();
    transform(fit(raw, width, height, &matrix, &processing), &processing, MAX_PALETTE_COLORS)
}

/// Convertit un média (image, GIF, ZIP) frame par frame.
pub fn render_bytes(bytes: &[u8], options: &RenderOptions, caps: &Capabilities) -> Result<Vec<Frame>, String> {
    let animation = decode_image(bytes)?;
    Ok(animation
        .frames
        .iter()
        .map(|frame| {
            let raw: Vec<u8> = frame.pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
            let mut out = render_raw(&raw, frame.width, frame.height, options, caps);
            out.duration_ms = frame.duration_ms;
            out
        })
        .collect())
}

pub fn render_file(path: &Path, options: &RenderOptions, caps: &Capabilities) -> Result<Vec<Frame>, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("lecture de {} : {e}", path.display()))?;
    render_bytes(&bytes, options, caps)
}

pub fn to_raw(frames: &[Frame]) -> Vec<RawFrame> {
    frames
        .iter()
        .map(|f| RawFrame {
            bytes: f.to_raw_rgb888(),
            delay_ms: f.duration_ms,
        })
        .collect()
}

/// Frame noire : écran vidé quand aucun média n'est sélectionné.
pub fn blank(caps: &Capabilities) -> RawFrame {
    RawFrame {
        bytes: vec![0; caps.width as usize * caps.height as usize * 3],
        delay_ms: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, RgbImage};
    use std::io::Cursor;

    fn png(w: u32, h: u32) -> Vec<u8> {
        let img = RgbImage::from_fn(w, h, |x, _| image::Rgb([x as u8, 0, 0]));
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Png).unwrap();
        out.into_inner()
    }

    fn caps() -> Capabilities {
        Capabilities {
            width: 64,
            height: 32,
            chain_length: 2,
            driver: "SUM2030".into(),
            max_fps: 290,
        }
    }

    /// Régression : en mode Crop, certaines tailles donnaient une largeur
    /// tronquée (63 au lieu de 64) et un index hors limites.
    #[test]
    fn toutes_les_tailles_source_et_tous_les_modes() {
        use crate::models::FitMode;
        let sizes = [1u32, 2, 3, 7, 31, 32, 33, 47, 63, 64, 65, 85, 96, 100, 127, 128, 129, 170, 200, 333];
        for &w in &sizes {
            for &h in &sizes {
                let bytes = png(w, h);
                for fit_mode in [FitMode::Letterbox, FitMode::Crop, FitMode::Stretch] {
                    for rotation_deg in [0, 90] {
                        let options = RenderOptions { fit_mode, rotation_deg, ..Default::default() };
                        let frames = render_bytes(&bytes, &options, &caps()).unwrap();
                        assert_eq!(
                            (frames[0].width, frames[0].height),
                            (64, 32),
                            "source {w}x{h}, {fit_mode:?}, rotation {rotation_deg}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn rendu_a_la_taille_du_panneau_pour_chaque_rotation() {
        for rotation in [0, 90, 180, 270] {
            for fit_mode in [
                crate::models::FitMode::Letterbox,
                crate::models::FitMode::Crop,
                crate::models::FitMode::Stretch,
            ] {
                let options = RenderOptions {
                    rotation_deg: rotation,
                    fit_mode,
                    ..Default::default()
                };
                let frames = render_bytes(&png(100, 37), &options, &caps()).unwrap();
                assert_eq!((frames[0].width, frames[0].height), (64, 32), "rotation {rotation}");
                assert_eq!(frames[0].to_raw_rgb888().len(), 64 * 32 * 3);
            }
        }
    }
}
