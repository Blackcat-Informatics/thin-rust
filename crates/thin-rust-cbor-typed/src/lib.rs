// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Checked CBOR values over the shared borrowing wire engine.
#![forbid(unsafe_code)]
#![no_std]
pub use thin_rust_cbor_core::{Error, Event, Fixed, Float, Kind, Options, Reader, Storage, Writer};

/// Write one CBOR value.
pub trait Encode {
    /// Emit the events of this value.
    ///
    /// # Errors
    /// Return the first writer refusal.
    fn encode<S: Storage>(&self, out: &mut Writer<'_, S>) -> Result<(), Error>;
}

/// Read one value, borrowing definite strings from the input.
pub trait Decode<'a>: Sized {
    /// Consume one value. Confirm the containing item with [`Reader::finish`].
    ///
    /// # Errors
    /// Return the first wire, representation or range refusal.
    fn decode<S: Storage>(reader: &mut Reader<'a, S>) -> Result<Self, Error>;
}

/// Decode exactly one item with the default fixed storage.
///
/// # Errors
/// Return any decoding error, trailing bytes or structural validity failure.
pub fn from_slice<'a, T: Decode<'a>>(input: &'a [u8], options: Options) -> Result<T, Error> {
    let mut reader = Reader::<Fixed>::new(input, options)?;
    let value = T::decode(&mut reader)?;
    reader.finish()?;
    Ok(value)
}

/// Encode one item with default fixed storage and return the byte count.
/// Discard the destination on error.
///
/// # Errors
/// Return representation, storage or writer errors.
pub fn to_slice<T: Encode>(value: &T, out: &mut [u8], options: Options) -> Result<usize, Error> {
    let mut writer = Writer::<Fixed>::new(out, options);
    value.encode(&mut writer)?;
    writer.finish_len()
}

/// A representation mismatch at the start of the unexpected value.
#[must_use]
pub const fn mismatch(offset: usize) -> Error {
    Error {
        kind: Kind::Type,
        offset,
    }
}

/// Consume exactly the requested event.
///
/// # Errors
/// Return a reader error or [`Kind::Type`] at the event start.
pub fn require<S: Storage>(reader: &mut Reader<'_, S>, expected: Event<'_>) -> Result<(), Error> {
    let at = reader.position();
    if reader.next_event()? == Some(expected) {
        Ok(())
    } else {
        Err(mismatch(at))
    }
}

macro_rules! scalar {
    ($ty:ty,$case:ident) => {
        impl Encode for $ty {
            fn encode<S: Storage>(&self, out: &mut Writer<'_, S>) -> Result<(), Error> {
                out.event(&Event::$case(*self))
            }
        }
        impl<'a> Decode<'a> for $ty {
            fn decode<S: Storage>(reader: &mut Reader<'a, S>) -> Result<Self, Error> {
                let at = reader.position();
                if let Some(Event::$case(value)) = reader.next_event()? {
                    Ok(value)
                } else {
                    Err(mismatch(at))
                }
            }
        }
    };
}
scalar!(bool, Bool);
scalar!(Float, Float);
scalar!(u64, Unsigned);

macro_rules! borrowed {
    ($ty:ty,$case:ident) => {
        impl Encode for &$ty {
            fn encode<S: Storage>(&self, out: &mut Writer<'_, S>) -> Result<(), Error> {
                out.event(&Event::$case(self))
            }
        }
        impl<'a> Decode<'a> for &'a $ty {
            fn decode<S: Storage>(reader: &mut Reader<'a, S>) -> Result<Self, Error> {
                let at = reader.position();
                if let Some(Event::$case(value)) = reader.next_event()? {
                    Ok(value)
                } else {
                    Err(mismatch(at))
                }
            }
        }
    };
}
borrowed!(str, Text);
borrowed!([u8], Bytes);

macro_rules! integer {
    ($($ty:ty),*)=>{$(
        impl Encode for $ty{
            fn encode<S:Storage>(&self,out:&mut Writer<'_,S>)->Result<(),Error>{out.integer(i128::from(*self))}
        }
        impl<'a> Decode<'a> for $ty{
            fn decode<S:Storage>(reader:&mut Reader<'a,S>)->Result<Self,Error>{
                let offset=reader.position();
                let n=match reader.next_event()?{
                    Some(Event::Unsigned(n))=>i128::from(n),
                    Some(Event::Negative(n))=>!i128::from(n),
                    _=>return Err(mismatch(offset))
                };
                Self::try_from(n).map_err(|_range|Error{kind:Kind::Range,offset})
            }
        }
    )*}
}
integer!(u8, u16, u32, i8, i16, i32, i64);

impl Encode for () {
    fn encode<S: Storage>(&self, out: &mut Writer<'_, S>) -> Result<(), Error> {
        out.event(&Event::Null)
    }
}
impl<'a> Decode<'a> for () {
    fn decode<S: Storage>(reader: &mut Reader<'a, S>) -> Result<Self, Error> {
        require(reader, Event::Null)
    }
}

/// A value carrying an explicit CBOR tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tagged<const TAG: u64, T>(pub T);
impl<const TAG: u64, T: Encode> Encode for Tagged<TAG, T> {
    fn encode<S: Storage>(&self, out: &mut Writer<'_, S>) -> Result<(), Error> {
        out.event(&Event::Tag(TAG))?;
        self.0.encode(out)
    }
}
impl<'a, const TAG: u64, T: Decode<'a>> Decode<'a> for Tagged<TAG, T> {
    fn decode<S: Storage>(reader: &mut Reader<'a, S>) -> Result<Self, Error> {
        require(reader, Event::Tag(TAG))?;
        Ok(Self(T::decode(reader)?))
    }
}

impl<T: Encode, const N: usize> Encode for [T; N] {
    fn encode<S: Storage>(&self, out: &mut Writer<'_, S>) -> Result<(), Error> {
        out.event(&Event::BeginArray(Some(N as u64)))?;
        for value in self {
            value.encode(out)?;
        }
        out.event(&Event::End)
    }
}
impl<'a, T: Decode<'a> + Default, const N: usize> Decode<'a> for [T; N] {
    fn decode<S: Storage>(reader: &mut Reader<'a, S>) -> Result<Self, Error> {
        require(reader, Event::BeginArray(Some(N as u64)))?;
        let mut result = core::array::from_fn(|_| T::default());
        for value in &mut result {
            *value = T::decode(reader)?;
        }
        require(reader, Event::End)?;
        Ok(result)
    }
}

/// RFC 8746 numeric array over a definite byte string. Access is unaligned
/// and preserves every floating-point payload and sign bit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypedArray<'a> {
    tag: u64,
    bytes: &'a [u8],
    width: usize,
}
impl<'a> TypedArray<'a> {
    /// Check the numeric array tag and exact element alignment.
    ///
    /// # Errors
    /// Return [`Kind::Type`] at zero for a reserved tag or partial element.
    pub fn new(tag: u64, bytes: &'a [u8]) -> Result<Self, Error> {
        if !(64..=87).contains(&tag) || tag == 76 {
            return Err(mismatch(0));
        }
        let width = 1 << ((tag & 3) + u64::from(tag >= 80));
        if !bytes.len().is_multiple_of(width) {
            return Err(mismatch(0));
        }
        Ok(Self { tag, bytes, width })
    }
    /// The RFC 8746 tag, including element type and byte order.
    #[must_use]
    pub fn tag(self) -> u64 {
        self.tag
    }
    /// Count of complete elements.
    #[must_use]
    pub fn len(self) -> usize {
        self.bytes.len() / self.width
    }
    /// Whether this array contains no elements.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.bytes.is_empty()
    }
    /// Return the exact element bits in the low bits of a native integer.
    /// Return none outside the array.
    #[must_use]
    pub fn bits(self, index: usize) -> Option<u128> {
        let bytes = self
            .bytes
            .get(index.checked_mul(self.width)?..)?
            .get(..self.width)?;
        let mut word = [0; 16];
        if self.tag & 4 == 0 {
            word[16 - self.width..].copy_from_slice(bytes);
            Some(u128::from_be_bytes(word))
        } else {
            word[..self.width].copy_from_slice(bytes);
            Some(u128::from_le_bytes(word))
        }
    }
}
impl Encode for TypedArray<'_> {
    fn encode<S: Storage>(&self, out: &mut Writer<'_, S>) -> Result<(), Error> {
        out.event(&Event::Tag(self.tag))?;
        self.bytes.encode(out)
    }
}
impl<'a> Decode<'a> for TypedArray<'a> {
    fn decode<S: Storage>(reader: &mut Reader<'a, S>) -> Result<Self, Error> {
        let offset = reader.position();
        let Some(Event::Tag(tag)) = reader.next_event()? else {
            return Err(mismatch(offset));
        };
        Self::new(tag, <&[u8]>::decode(reader)?).map_err(|_error| mismatch(offset))
    }
}

/// An unsigned integer in the inclusive interval LO through HI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounded<const LO: u64, const HI: u64>(u64);
impl<const LO: u64, const HI: u64> Bounded<LO, HI> {
    /// Construct a value in range.
    ///
    /// # Errors
    /// Return [`Kind::Range`] at zero for a value outside the interval.
    pub fn new(value: u64) -> Result<Self, Error> {
        if (LO..=HI).contains(&value) {
            Ok(Self(value))
        } else {
            Err(Error {
                kind: Kind::Range,
                offset: 0,
            })
        }
    }
    /// Return the checked number.
    #[must_use]
    pub fn get(self) -> u64 {
        self.0
    }
}
impl<const LO: u64, const HI: u64> Encode for Bounded<LO, HI> {
    fn encode<S: Storage>(&self, out: &mut Writer<'_, S>) -> Result<(), Error> {
        self.0.encode(out)
    }
}
impl<'a, const LO: u64, const HI: u64> Decode<'a> for Bounded<LO, HI> {
    fn decode<S: Storage>(reader: &mut Reader<'a, S>) -> Result<Self, Error> {
        let offset = reader.position();
        Self::new(u64::decode(reader)?).map_err(|error| Error { offset, ..error })
    }
}
