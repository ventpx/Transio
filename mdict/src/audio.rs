//! Decode audio from local MDD bytes. No URL, playlist, or executable file
//! from the dictionary is ever passed to an operating system media player.
use std::{error::Error, io::Cursor, sync::Arc};
use symphonia::core::{
    audio::SampleBuffer, errors::Error as MediaError, io::MediaSourceStream, probe::Hint,
};

/// Converts one short pronunciation to little-endian signed 16-bit PCM WAVE.
/// Both encoded bytes and duration are bounded before playback starts.
pub fn decode_pronunciation(mut bytes: Arc<[u8]>) -> Result<Vec<u8>, Box<dyn Error>> {
    if bytes.len() > 1536 * 1024 {
        return Err("Pronunciation exceeds the dictionary audio limit.".into());
    }
    if bytes.starts_with(&[0xff, 0xf9]) {
        normalize_adts(Arc::make_mut(&mut bytes))?;
    }
    let stream = MediaSourceStream::new(Box::new(Cursor::new(bytes)), Default::default());
    let mut format = symphonia::default::get_probe()
        .format(
            &Hint::new(),
            stream,
            &Default::default(),
            &Default::default(),
        )?
        .format;
    let track = format
        .default_track()
        .ok_or("Missing pronunciation track.")?;
    let id = track.id;
    let mut decoder =
        symphonia::default::get_codecs().make(&track.codec_params, &Default::default())?;
    let mut output = Cursor::new(Vec::new());
    let mut destination = Some(&mut output);
    let mut writer: Option<hound::WavWriter<_>> = None;
    let mut frames = 0;
    loop {
        let packet = match format.next_packet() {
            Ok(packet) if packet.track_id() == id => packet,
            Ok(_) => continue,
            Err(MediaError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.into()),
        };
        let audio = decoder.decode(&packet)?;
        let spec = *audio.spec();
        let channels = spec.channels.count();
        frames += audio.frames();
        if !(1..=2).contains(&channels)
            || !(1..=96_000).contains(&spec.rate)
            || frames > 60 * spec.rate as usize
        {
            return Err("Invalid or excessive dictionary audio format or duration.".into());
        }
        let wave = hound::WavSpec {
            channels: channels as u16,
            sample_rate: spec.rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        if let Some(dest) = destination.take() {
            writer = Some(hound::WavWriter::new(dest, wave)?);
        }
        if let Some(w) = &mut writer {
            if w.spec() != wave {
                return Err("Audio format changed during playback.".into());
            }
            let mut samples = SampleBuffer::<i16>::new(audio.frames() as u64, spec);
            samples.copy_interleaved_ref(audio);
            for sample in samples.samples() {
                w.write_sample(*sample)?;
            }
        }
    }
    writer.ok_or("Empty pronunciation.")?.finalize()?;
    Ok(output.into_inner())
}

#[test]
fn decodes_pcm_from_numbered_mdd_and_rejects_images() {
    let dictionary = crate::Dictionary::open(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sample.mdx"),
    )
    .unwrap();
    let sound = dictionary.resource("media/word.wav").unwrap().unwrap();
    let data = decode_pronunciation(sound.into()).unwrap();
    let mut wave = hound::WavReader::new(Cursor::new(data)).unwrap();
    assert_eq!(wave.spec().sample_rate, 8000);
    assert_eq!(wave.spec().bits_per_sample, 16);
    assert_eq!(wave.samples::<i16>().next().unwrap().unwrap(), 0);
    let image = dictionary
        .resource("img/pixel%20icon.gif")
        .unwrap()
        .unwrap();
    assert!(decode_pronunciation(image.into()).is_err());
}

// afconvert also writes MPEG-2 AAC-LC, whereas Symphonia 0.5 recognizes
// the MPEG-4 ADTS sync marker only. These unprotected LC frames carry the
// same audio. Change only the ID bit, at validated frame boundaries.
fn normalize_adts(mut bytes: &mut [u8]) -> Result<(), &'static str> {
    while !bytes.is_empty() {
        if bytes.len() < 7 || !bytes.starts_with(&[0xff, 0xf9]) || bytes[2] >> 6 != 1 {
            return Err("Expected an MPEG-2 ADTS AAC-LC frame.");
        }
        let length = (usize::from(bytes[3] & 3) << 11)
            | (usize::from(bytes[4]) << 3)
            | usize::from(bytes[5] >> 5);
        if !(8..=bytes.len()).contains(&length) {
            return Err("Invalid ADTS frame length.");
        }
        bytes[1] = 0xf1;
        bytes = &mut bytes[length..];
    }
    Ok(())
}

#[test]
fn reads_apple_adts_and_rejects_a_truncated_following_frame() {
    // Mono silence at 44100 Hz, generated with afconvert -f adts -d aac.
    let frame = [0xff, 0xf9, 0x50, 0x60, 0x01, 0x60, 0, 0, 0xd0, 0, 0x07];
    let mut clip = frame.repeat(4);
    let pcm = decode_pronunciation(clip.clone().into()).unwrap();
    let wav = hound::WavReader::new(Cursor::new(pcm)).unwrap();
    assert_eq!(wav.spec().sample_rate, 44100);
    assert_eq!(wav.duration(), 4096);
    clip.pop();
    assert!(decode_pronunciation(clip.into()).is_err());
}
