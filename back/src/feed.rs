//! Flux vidéo d'un panneau : un thread lit la copie stockée avec ffmpeg, à
//! partir d'une frame donnée et en boucle, convertit chaque frame pour le
//! panneau et la dépose dans un petit tampon borné. Mémoire constante quelle
//! que soit la durée de la vidéo ; le flux s'arrête quand il est abandonné.

use tokio::sync::mpsc;
use tracing::warn;

use crate::{
    render::render_raw,
    state::{RawFrame, VideoSpec},
    video::{VideoReader, VIDEO_FRAME_MS},
};

/// Frames converties d'avance dans le canal (le lecteur en garde quelques-unes de plus).
const CHANNEL_FRAMES: usize = 8;

pub struct VideoFeed {
    pub rx: mpsc::Receiver<(u32, RawFrame)>,
}

/// Frames avant la fin à partir desquelles la passe suivante est préparée
/// (ffmpeg déjà lancé au début de la vidéo : bouclage sans coupure).
const PREPARE_LOOP_FRAMES: u32 = 12;

/// Démarre la lecture de `spec` à la frame `start`, en boucle.
pub fn spawn(spec: VideoSpec, start: u32) -> VideoFeed {
    let (tx, rx) = mpsc::channel(CHANNEL_FRAMES);
    let spawned = std::thread::Builder::new().name("flux-video".into()).spawn(move || {
        let meta = spec.meta;
        let count = meta.frame_count.max(1);
        let open = |frame: u32| match VideoReader::open(&spec.path, meta, frame) {
            Ok(reader) => Some(reader),
            Err(e) => {
                warn!(error = %e, "Lecture de la vidéo impossible");
                None
            }
        };
        let (w, h) = (meta.width as usize, meta.height as usize);
        let mut index = start % count;
        let Some(mut reader) = open(index) else { return };
        let mut next: Option<VideoReader> = None;
        // Frames lues dans la passe en cours (0 à la fin = fichier illisible : arrêt).
        let mut in_pass = 0u32;
        loop {
            // Approche de la fin : on lance déjà la passe suivante.
            if next.is_none() && index + PREPARE_LOOP_FRAMES >= count {
                next = open(0);
            }
            let Some(raw) = reader.next_frame() else {
                if in_pass == 0 {
                    warn!("Aucune image lue dans la vidéo : lecture arrêtée");
                    return;
                }
                in_pass = 0;
                // Fin de la vidéo (ou frame en trop/en moins) : on enchaîne au début.
                match next.take().or_else(|| open(0)) {
                    Some(fresh) => {
                        reader = fresh;
                        index = 0;
                        continue;
                    }
                    None => return,
                }
            };
            let frame = render_raw(raw, w, h, &spec.options, &spec.caps);
            let raw = RawFrame { bytes: frame.to_raw_rgb888(), delay_ms: VIDEO_FRAME_MS };
            // Erreur = flux abandonné (changement de média, de réglage, saut…).
            if tx.blocking_send((index, raw)).is_err() {
                return;
            }
            in_pass += 1;
            index += 1;
            if index >= count {
                in_pass = 0;
                // Toutes les frames annoncées sont passées : passe suivante.
                if let Some(fresh) = next.take().or_else(|| open(0)) {
                    reader = fresh;
                }
                index = 0;
            }
        }
    });
    if let Err(e) = spawned {
        warn!(error = %e, "Thread de lecture vidéo impossible à créer");
    }
    VideoFeed { rx }
}
