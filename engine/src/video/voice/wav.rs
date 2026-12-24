//! The check of a clip (AC-V31): a small reader of WAV files, and the two questions that show a bad reading without
//! listening to it: is there a voice at all, and is it long enough for its words. The bytes come from outside, so every
//! length is checked before it is used and nothing here can panic.

/// The loudest 50 ms of a clip must reach this level, in dB below full scale. Measured on 169 voice clips of the
/// owner's own films (62 of them from the Gemini voice): the quietest clip reaches -14.7, and the pauses between words
/// lie at about -60. So -45 is 30 dB below any real clip and still above the noise of a recording with nobody in it.
const SILENT_DB: f64 = -45.0;
/// The most words that a voice can say in a second. The owner's films run at about 2.7 with their pauses, and the
/// fastest single Vietnamese clip measured runs at 4.74. A clip above 8 has lost a large part of its words.
const MOST_WORDS_PER_SECOND: f64 = 8.0;
const WINDOWS_PER_SECOND: usize = 20;

/// Why a clip cannot be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// Not a whole WAV file with one 16 bit channel.
    NotSound,
    Silent,
    TooShort,
}

/// The seconds of a clip that is good for these words.
pub fn check(bytes: &[u8], words: &str) -> Result<f64, Fault> {
    let (rate, sound) = read(bytes).ok_or(Fault::NotSound)?;
    let window = (rate as usize / WINDOWS_PER_SECOND).max(1);
    let loud = |samples: &[u8]| level(samples) > SILENT_DB;
    let windows = || sound.chunks(window * 2);
    let first = windows().position(loud).ok_or(Fault::Silent)?;
    let last = windows().rposition(loud).unwrap_or(first);
    // From the first loud window to the last one: silence around the voice does not make it longer.
    let voice = (last + 1 - first) as f64 / WINDOWS_PER_SECOND as f64;
    // A sign that stands alone, such as a dash, is not said.
    let count = words.split_whitespace().filter(|word| word.chars().any(char::is_alphanumeric)).count();
    if (count as f64) > voice * MOST_WORDS_PER_SECOND {
        return Err(Fault::TooShort);
    }
    Ok((sound.len() / 2) as f64 / f64::from(rate))
}

/// The WAV file of bare 16 bit samples with one channel.
pub fn file(rate: u32, sound: &[u8]) -> Vec<u8> {
    let length = sound.len() as u32;
    let mut file = Vec::with_capacity(44 + sound.len());
    file.extend(b"RIFF");
    file.extend((36 + length).to_le_bytes());
    file.extend(b"WAVEfmt \x10\0\0\0\x01\0\x01\0");
    file.extend(rate.to_le_bytes());
    file.extend((rate * 2).to_le_bytes());
    file.extend(b"\x02\0\x10\0data");
    file.extend(length.to_le_bytes());
    file.extend(sound);
    file
}

/// The level of some 16 bit samples, in dB below full scale.
fn level(samples: &[u8]) -> f64 {
    let squares: f64 = samples.chunks_exact(2).map(|pair| f64::from(i16::from_le_bytes([pair[0], pair[1]])).powi(2)).sum();
    10.0 * (squares / (samples.len() / 2).max(1) as f64 / 32768f64.powi(2)).log10()
}

/// The rate and the samples of a WAV file with one 16 bit channel. The sound must have the length that the file
/// declares: a shorter one was cut on its way.
fn read(bytes: &[u8]) -> Option<(u32, &[u8])> {
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let (mut rest, mut rate, mut sound) = (&bytes[12..], None, None);
    while !rest.is_empty() {
        let (name, length) = (rest.get(..4)?, number(rest, 4)? as usize);
        let body = rest.get(8..)?.get(..length)?;
        match name {
            b"fmt " => rate = Some(format(body)?),
            b"data" if sound.is_none() => sound = Some(body),
            _ => {}
        }
        // A chunk of odd length has one byte more, which the last chunk of some files leaves out.
        rest = rest.get(8 + length + length % 2..).unwrap_or_default();
    }
    let sound = sound.filter(|sound| !sound.is_empty() && sound.len() % 2 == 0)?;
    Some((rate?, sound))
}

/// The rate that a format chunk declares, when it is plain 16 bit sound with one channel.
fn format(chunk: &[u8]) -> Option<u32> {
    let short = |at: usize| Some(u16::from_le_bytes(chunk.get(at..at + 2)?.try_into().ok()?));
    let rate = number(chunk, 4)?;
    let plain = short(0)? == 1 && short(2)? == 1 && short(12)? == 2 && short(14)? == 16;
    (plain && (8_000..=96_000).contains(&rate) && number(chunk, 8)? == rate * 2).then_some(rate)
}

fn number(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORDS: &str = "Lãi kép làm tiền tiết kiệm tăng nhanh hơn"; // 9 words

    /// A WAV file from its parts, so that each test can break one of them.
    fn wav(rate: u32, channels: u16, bits: u16, samples: &[i16]) -> Vec<u8> {
        let data: Vec<u8> = samples.iter().flat_map(|sample| sample.to_le_bytes()).collect();
        let block = channels * bits / 8;
        let mut file = b"RIFF".to_vec();
        file.extend((36 + data.len() as u32).to_le_bytes());
        file.extend(b"WAVEfmt ");
        file.extend(16u32.to_le_bytes());
        file.extend(1u16.to_le_bytes());
        file.extend(channels.to_le_bytes());
        file.extend(rate.to_le_bytes());
        file.extend((rate * u32::from(block)).to_le_bytes());
        file.extend(block.to_le_bytes());
        file.extend(bits.to_le_bytes());
        file.extend(b"data");
        file.extend((data.len() as u32).to_le_bytes());
        file.extend(data);
        file
    }

    fn tone(rate: u32, seconds: f64, level: f64) -> Vec<i16> {
        (0..(f64::from(rate) * seconds) as usize)
            .map(|at| ((at as f64 / f64::from(rate) * 220.0 * std::f64::consts::TAU).sin() * level * 32767.0) as i16)
            .collect()
    }

    #[test]
    fn a_sound_clip_gives_its_seconds_at_the_rate_of_its_header() {
        for rate in [24_000, 16_000, 48_000] {
            let seconds = check(&wav(rate, 1, 16, &tone(rate, 3.5, 0.25)), WORDS).unwrap();
            assert!((seconds - 3.5).abs() < 0.001, "{rate}: {seconds}");
        }
    }

    /// Real speech from the repository: 22 words in 11 seconds.
    #[test]
    fn recorded_speech_passes() {
        let speech = include_bytes!("../../../assets/speech-check/jfk.wav");
        let words = "And so my fellow Americans ask not what your country can do for you ask what you can do for your country";
        assert_eq!(check(speech, words), Ok(11.0));
    }

    #[test]
    fn chunks_around_the_sound_are_passed_over() {
        let mut file = wav(24_000, 1, 16, &tone(24_000, 3.0, 0.25));
        let list = [b"LIST".as_slice(), &3u32.to_le_bytes(), b"abc\0"].concat();
        file.splice(12..12, list.clone());
        file.extend(&list);
        let length = file.len() as u32 - 8;
        file[4..8].copy_from_slice(&length.to_le_bytes());
        assert_eq!(check(&file, WORDS), Ok(3.0));
    }

    #[test]
    fn a_silent_clip_is_a_fault() {
        for level in [0.0, 0.001, 0.005] {
            assert_eq!(check(&wav(24_000, 1, 16, &tone(24_000, 4.0, level)), WORDS), Err(Fault::Silent), "{level}");
        }
        // The quietest clip measured, 15 dB quieter again, is still a voice.
        assert_eq!(check(&wav(24_000, 1, 16, &tone(24_000, 4.0, 0.045)), WORDS), Ok(4.0));
    }

    #[test]
    fn a_clip_much_too_short_for_its_words_is_a_fault() {
        assert_eq!(check(&wav(24_000, 1, 16, &tone(24_000, 1.0, 0.25)), WORDS), Err(Fault::TooShort));
        // The fastest clip measured says 4.74 words a second.
        assert!(check(&wav(24_000, 1, 16, &tone(24_000, 9.0 / 4.74, 0.25)), WORDS).is_ok());
        // One second of voice in a long silence is one second of voice.
        let mut padded = vec![0; 48_000];
        padded.extend(tone(24_000, 1.0, 0.25));
        padded.extend(vec![0; 48_000]);
        assert_eq!(check(&wav(24_000, 1, 16, &padded), WORDS), Err(Fault::TooShort));
        // A dash is not a word, and one short word is a short clip.
        assert!(check(&wav(24_000, 1, 16, &tone(24_000, 0.3, 0.25)), "Vâng — … –").is_ok());
    }

    #[test]
    fn a_file_that_is_not_a_whole_wav_with_one_16_bit_channel_is_a_fault_and_never_a_panic() {
        let good = wav(24_000, 1, 16, &tone(24_000, 3.0, 0.25));
        // Every cut of the header and some of the sound.
        for length in (0..60).chain([1000, good.len() - 1]) {
            assert_eq!(check(&good[..length], WORDS), Err(Fault::NotSound), "cut at {length}");
        }
        // Every byte of the header with other values: a fault or a sound, but no panic.
        for at in 0..44 {
            for value in [0, 1, 0x7F, 0xFF] {
                let mut bad = good.clone();
                bad[at] = value;
                let _ = check(&bad, WORDS);
            }
        }
        let samples = tone(24_000, 3.0, 0.25);
        assert_eq!(check(&wav(24_000, 2, 16, &samples), WORDS), Err(Fault::NotSound));
        assert_eq!(check(&wav(24_000, 1, 8, &samples), WORDS), Err(Fault::NotSound));
        assert_eq!(check(&wav(0, 1, 16, &samples), WORDS), Err(Fault::NotSound));
        assert_eq!(check(&wav(24_000, 1, 16, &[]), WORDS), Err(Fault::NotSound));
        // A length that names more sound than the file holds, and one that names less with nothing after it that is a chunk.
        for declared in [good.len() as u32, u32::MAX, 10] {
            let mut bad = good.clone();
            bad[40..44].copy_from_slice(&declared.to_le_bytes());
            assert_eq!(check(&bad, WORDS), Err(Fault::NotSound), "{declared}");
        }
        assert_eq!(check(b"<html>not a sound</html>", WORDS), Err(Fault::NotSound));
    }
}
