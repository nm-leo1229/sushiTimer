use std::sync::{mpsc, OnceLock};
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC};

fn tone(volume: u8) -> Vec<u8> {
    const RATE: u32 = 48000;
    const COUNT: u32 = RATE * 91 / 1000;
    let mut wav = Vec::with_capacity((44 + COUNT * 2) as usize);
    wav.extend(b"RIFF");
    wav.extend((36 + COUNT * 2).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(1u16.to_le_bytes());
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 2).to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend((COUNT * 2).to_le_bytes());
    for i in 0..COUNT {
        let phase = std::f32::consts::TAU * 1500.0 * i as f32 / RATE as f32;
        let fade = i.min(COUNT - 1 - i).min(48) as f32 / 48.0;
        let sample = (phase.sin() * fade * 73.4 * volume as f32) as i16;
        wav.extend(sample.to_le_bytes());
    }
    wav
}

pub fn play(volume: u8) {
    if volume == 0 {
        return;
    }
    static PLAYER: OnceLock<mpsc::SyncSender<u8>> = OnceLock::new();
    let tx = PLAYER.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            for volume in rx {
                let wav = tone(volume);
                // Keep the buffer alive until WinMM finishes on this worker.
                unsafe {
                    PlaySoundW(
                        wav.as_ptr().cast(),
                        std::ptr::null_mut(),
                        SND_MEMORY | SND_NODEFAULT | SND_SYNC,
                    );
                }
            }
        });
        tx
    });
    let _ = tx.try_send(volume);
}

#[test]
fn reference_tone() {
    let wav = tone(50);
    assert_eq!(wav.len(), 44 + 4368 * 2);
    let samples: Vec<_> = wav[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|s| i16::from_le_bytes([s[0], s[1]]))
        .collect();
    assert_eq!(
        samples.windows(2).filter(|w| w[0] <= 0 && w[1] > 0).count(),
        137
    );
    assert_eq!(samples.iter().max(), Some(&3670));
    assert!(tone(0)[44..].iter().all(|s| *s == 0));
}

#[test]
#[ignore = "plays a short tone on the Windows default audio device"]
fn playback_on_windows() {
    let wav = tone(15);
    let ok = unsafe {
        PlaySoundW(
            wav.as_ptr().cast(),
            std::ptr::null_mut(),
            SND_MEMORY | SND_NODEFAULT | SND_SYNC,
        )
    };
    assert_ne!(ok, 0);
}
