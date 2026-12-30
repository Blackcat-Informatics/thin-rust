// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Reading base64 text, whole or in pieces.

use crate::Base64Error;

/// What a reader does with space, tab, carriage return and line feed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Whitespace {
    /// Each of the four is refused like any byte outside the alphabet.
    Refuse,
    /// The four are passed over between any two characters, before the first
    /// and after the last.
    Skip,
}

/// The six bits of each byte of an alphabet that ends in `high`; 64 for every
/// other byte.
const fn values(high: [u8; 2]) -> [u8; 256] {
    let mut values = [64; 256];
    let mut value = 0;
    while value < 64 {
        let digit = match value {
            0..=25 => b'A' + value,
            26..=51 => b'a' + (value - 26),
            52..=61 => b'0' + (value - 52),
            62 => high[0],
            _ => high[1],
        };
        values[digit as usize] = value;
        value += 1;
    }
    values
}

/// The alphabet of RFC 4648 section 4.
const STANDARD: [u8; 256] = values(*b"+/");

/// The alphabet of section 5.
const URL_SAFE: [u8; 256] = values(*b"-_");

/// The bytes that one complete group of four characters stands for.
struct Group {
    bytes: [u8; 3],
    len: usize,
}

/// The open state of one read. `URL` selects the form: the standard alphabet
/// with required padding, or the URL and filename safe alphabet without it.
#[derive(Clone, Copy, Debug)]
struct State<const URL: bool> {
    whitespace: Whitespace,
    /// Bytes of text consumed so far.
    offset: usize,
    /// The values of the open group, first character highest.
    bits: u32,
    /// Alphabet characters and padding characters in the open group.
    symbols: u8,
    padding: u8,
    /// The offset of the last alphabet character.
    last_symbol: usize,
    /// A padded group has closed the text.
    closed: bool,
}

impl<const URL: bool> State<URL> {
    const VALUES: &'static [u8; 256] = if URL { &URL_SAFE } else { &STANDARD };

    const fn new(whitespace: Whitespace) -> Self {
        Self {
            whitespace,
            offset: 0,
            bits: 0,
            symbols: 0,
            padding: 0,
            last_symbol: 0,
            closed: false,
        }
    }

    #[inline]
    fn step(&mut self, byte: u8) -> Result<Option<Group>, Base64Error> {
        let offset = self.offset;
        self.offset = offset.checked_add(1).ok_or(Base64Error::LengthOverflow)?;
        let value = Self::VALUES[usize::from(byte)];
        if value < 64 {
            if self.closed {
                return Err(Base64Error::TrailingData { offset });
            }
            if self.padding != 0 {
                return Err(Base64Error::MisplacedPadding { offset });
            }
            self.bits = (self.bits << 6) | u32::from(value);
            self.symbols += 1;
            self.last_symbol = offset;
            return Ok((self.symbols == 4).then(|| self.take()));
        }
        if !URL && byte == b'=' {
            if self.closed {
                return Err(Base64Error::TrailingData { offset });
            }
            // One byte is two characters and two `=`; two bytes are three and one.
            if self.symbols < 2 {
                return Err(Base64Error::MisplacedPadding { offset });
            }
            self.unused_bits_are_zero()?;
            self.padding += 1;
            return Ok((self.symbols + self.padding == 4).then(|| {
                self.closed = true;
                self.take()
            }));
        }
        if self.whitespace == Whitespace::Skip && matches!(byte, b' ' | b'\t' | b'\r' | b'\n') {
            return Ok(None);
        }
        Err(Base64Error::InvalidByte { offset, byte })
    }

    /// Checks that the open group, which holds two or three characters, has
    /// no bit set that no byte takes.
    #[inline]
    fn unused_bits_are_zero(&self) -> Result<(), Base64Error> {
        let unused = if self.symbols == 2 { 0b1111 } else { 0b11 };
        if self.bits & unused == 0 {
            Ok(())
        } else {
            Err(Base64Error::NonzeroUnusedBits {
                offset: self.last_symbol,
            })
        }
    }

    /// Closes the open group, which holds two, three or four characters.
    #[inline]
    fn take(&mut self) -> Group {
        let symbols = usize::from(self.symbols);
        let [_, first, second, third] = (self.bits << (6 * (4 - symbols))).to_be_bytes();
        self.bits = 0;
        self.symbols = 0;
        self.padding = 0;
        Group {
            bytes: [first, second, third],
            len: symbols - 1,
        }
    }

    /// Ends the text. The URL form may end in a group of two or three
    /// characters, which this closes and returns; the standard form may not
    /// end inside a group.
    #[inline]
    fn finish(&mut self) -> Result<Option<Group>, Base64Error> {
        match self.symbols {
            0 => Ok(None),
            2 | 3 if URL => {
                self.unused_bits_are_zero()?;
                Ok(Some(self.take()))
            }
            _ => Err(Base64Error::IncompleteGroup {
                offset: self.offset,
            }),
        }
    }

    /// Reads all of `text` and hands the bytes of each completed group to
    /// `emit`. Whole groups of alphabet characters are read four at a time;
    /// everything else goes through `step`.
    #[inline]
    fn read(&mut self, mut text: &[u8], mut emit: impl FnMut(&[u8])) -> Result<(), Base64Error> {
        loop {
            if self.symbols == 0 && !self.closed {
                let mut whole = 0;
                for &[a, b, c, d] in text.as_chunks::<4>().0 {
                    let [a, b, c, d] = [a, b, c, d].map(|byte| Self::VALUES[usize::from(byte)]);
                    if (a | b | c | d) >= 64 {
                        break;
                    }
                    let bits =
                        u32::from(a) << 18 | u32::from(b) << 12 | u32::from(c) << 6 | u32::from(d);
                    emit(&bits.to_be_bytes()[1..]);
                    whole += 4;
                }
                self.offset = self
                    .offset
                    .checked_add(whole)
                    .ok_or(Base64Error::LengthOverflow)?;
                text = &text[whole..];
            }
            let Some((&byte, rest)) = text.split_first() else {
                return Ok(());
            };
            if let Some(group) = self.step(byte)? {
                emit(&group.bytes[..group.len]);
            }
            text = rest;
        }
    }

    /// Reads `text` as a whole text and returns the number of bytes it
    /// stands for.
    #[inline]
    fn whole_len(mut self, text: &[u8]) -> Result<usize, Base64Error> {
        let len = self.count(text)?;
        Ok(len + self.finish()?.map_or(0, |group| group.len))
    }

    /// Writes the bytes of `text`, a whole text, into `output`, which
    /// `whole_len` has sized.
    #[inline]
    fn write_whole(mut self, text: &[u8], output: &mut [u8]) -> Result<(), Base64Error> {
        let at = self.write(text, output)?;
        if let Some(group) = self.finish()? {
            output[at..at + group.len].copy_from_slice(&group.bytes[..group.len]);
        }
        Ok(())
    }

    /// Reads all of `text` and returns the number of bytes it completes.
    fn count(&mut self, text: &[u8]) -> Result<usize, Base64Error> {
        let mut len = 0;
        self.read(text, |bytes| len += bytes.len())?;
        Ok(len)
    }

    /// Writes what `text` completes into `output`, which `count` has sized,
    /// and returns its length.
    fn write(&mut self, text: &[u8], output: &mut [u8]) -> Result<usize, Base64Error> {
        let mut at = 0;
        self.read(text, |bytes| {
            output[at..at + bytes.len()].copy_from_slice(bytes);
            at += bytes.len();
        })?;
        Ok(at)
    }
}

/// A reader for text that arrives in pieces. The pieces can break anywhere,
/// inside a group or inside the padding, and offsets count from the start of
/// the first piece. It holds no buffer and allocates nothing.
///
/// ```
/// use thin_rust_base64::{Base64Decoder, Whitespace};
///
/// let mut reader = Base64Decoder::new(Whitespace::Skip);
/// let mut output = [0; 3];
/// assert_eq!(reader.feed(b"Zm9\n", &mut output), Ok(0));
/// assert_eq!(reader.feed(b"v", &mut output), Ok(3));
/// assert_eq!(&output, b"foo");
/// assert_eq!(reader.finish(), Ok(()));
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Base64Decoder {
    state: State<false>,
}

impl Base64Decoder {
    /// A reader at the start of a text.
    #[must_use]
    pub const fn new(whitespace: Whitespace) -> Self {
        Self {
            state: State::new(whitespace),
        }
    }

    /// Reads the next piece, writes the bytes of each group it completes to
    /// the front of `output` and returns their number.
    ///
    /// A piece of `n` bytes completes at most `n.div_ceil(4) * 3` bytes.
    ///
    /// # Errors
    ///
    /// Every [`Base64Error`] except `IncompleteGroup`. A refusal writes
    /// nothing and leaves the reader as it was before the call.
    pub fn feed(&mut self, text: &[u8], output: &mut [u8]) -> Result<usize, Base64Error> {
        let mut after = self.state;
        let needed = after.count(text)?;
        let available = output.len();
        if needed > available {
            return Err(Base64Error::OutputTooShort { needed, available });
        }
        self.state.write(text, output)?;
        Ok(needed)
    }

    /// Checks that the text read so far ends at the end of a group. Call it
    /// after the last piece.
    ///
    /// # Errors
    ///
    /// [`Base64Error::IncompleteGroup`] when the last group is open.
    pub fn finish(&self) -> Result<(), Base64Error> {
        // The standard form closes no group at the end, so a copy is checked.
        let mut state = self.state;
        state.finish().map(|_| ())
    }
}

/// The number of bytes that `text` stands for, after checking all of it.
///
/// # Errors
///
/// Every [`Base64Error`] that describes the text.
pub fn decoded_len(text: &[u8], whitespace: Whitespace) -> Result<usize, Base64Error> {
    State::<false>::new(whitespace).whole_len(text)
}

/// Decodes a whole text to the front of `output` and returns the number of
/// bytes written.
///
/// # Errors
///
/// Every [`Base64Error`] that describes the text, and
/// [`Base64Error::OutputTooShort`]. The text is checked before the size of
/// `output`, and a refusal writes nothing.
pub fn decode_to_slice(
    text: &[u8],
    whitespace: Whitespace,
    output: &mut [u8],
) -> Result<usize, Base64Error> {
    let needed = decoded_len(text, whitespace)?;
    let available = output.len();
    if needed > available {
        return Err(Base64Error::OutputTooShort { needed, available });
    }
    State::<false>::new(whitespace).write_whole(text, output)?;
    Ok(needed)
}

/// The number of bytes that `text`, unpadded and in the URL and filename safe
/// alphabet of RFC 4648 section 5, stands for, after checking all of it.
///
/// # Errors
///
/// Every [`Base64Error`] that describes such a text.
pub fn decoded_url_len(text: &[u8]) -> Result<usize, Base64Error> {
    State::<true>::new(Whitespace::Refuse).whole_len(text)
}

/// Decodes a whole unpadded text in the URL and filename safe alphabet of
/// RFC 4648 section 5 to the front of `output` and returns the number of bytes
/// written.
///
/// Each byte string has one accepted spelling: `=`, `+`, `/` and white space
/// are refused, and the unused bits of a last group of two or three characters
/// are zero.
///
/// ```
/// use thin_rust_base64::{Base64Error, decode_url_to_slice};
///
/// let mut bytes = [0; 2];
/// assert_eq!(decode_url_to_slice(b"-_8", &mut bytes), Ok(2));
/// assert_eq!(bytes, [0xfb, 0xff]);
/// assert_eq!(
///     decode_url_to_slice(b"-_8=", &mut bytes),
///     Err(Base64Error::InvalidByte { offset: 3, byte: b'=' })
/// );
/// ```
///
/// # Errors
///
/// [`Base64Error::InvalidByte`] for a byte outside the alphabet,
/// [`Base64Error::IncompleteGroup`] for a last group of one character,
/// [`Base64Error::NonzeroUnusedBits`], [`Base64Error::LengthOverflow`] and
/// [`Base64Error::OutputTooShort`]. The text is checked before the size of
/// `output`, and a refusal writes nothing.
pub fn decode_url_to_slice(text: &[u8], output: &mut [u8]) -> Result<usize, Base64Error> {
    let needed = decoded_url_len(text)?;
    let available = output.len();
    if needed > available {
        return Err(Base64Error::OutputTooShort { needed, available });
    }
    State::<true>::new(Whitespace::Refuse).write_whole(text, output)?;
    Ok(needed)
}
