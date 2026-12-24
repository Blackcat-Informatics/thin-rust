// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Conversions that wrap a lower layer's error in one variant.

/// `From` impls that wrap a source value into one variant of the target.
///
/// Each `Variant(Source)` entry generates `impl From<Source> for Target`,
/// whose body is `Self::Variant(value)`: the conversion `?` applies when a
/// lower layer's error crosses into this layer's.
///
/// A variant that holds a rendering of its sources rather than the sources
/// themselves takes them as one group, `Variant(Source, ..) as convert`, and
/// each body is `Self::Variant(convert(&value))` — `ToString::to_string` for a
/// variant that carries the source's message.
/// `Variant(Source, ..) via convert` passes the owned source to the conversion,
/// for an owner that must retain the original error rather than borrow it.
///
/// A generic target names its unbounded type parameters in an `impl<T, U>`
/// header. Both forms support that header, including source types that use the
/// parameters; the conversion must be valid for every instantiation.
///
/// ```rust
/// #[derive(Debug, PartialEq, Eq)]
/// enum Outer {
///     Parse(core::num::ParseIntError),
///     Utf8(core::str::Utf8Error),
/// }
///
/// thin_rust_error::variant_from!(Outer {
///     Parse(core::num::ParseIntError),
///     Utf8(core::str::Utf8Error),
/// });
///
/// fn read(text: &str) -> Result<u8, Outer> {
///     Ok(text.parse::<u8>()?)
/// }
///
/// assert!(matches!(read("x"), Err(Outer::Parse(_))));
/// assert_eq!(read("7"), Ok(7));
///
/// #[derive(Debug, PartialEq, Eq)]
/// enum Rendered {
///     Message(String),
/// }
///
/// thin_rust_error::variant_from!(Rendered {
///     Message(core::num::ParseIntError, core::str::Utf8Error) as ToString::to_string
/// });
///
/// let error = "x".parse::<u8>().unwrap_err();
/// assert_eq!(Rendered::from(error.clone()), Rendered::Message(error.to_string()));
///
/// #[derive(Debug, PartialEq, Eq)]
/// enum Operational<E> {
///     Read(E),
///     Message(String),
/// }
///
/// thin_rust_error::variant_from!(impl<E> Operational<E> {
///     Message(core::num::ParseIntError, core::fmt::Error) as ToString::to_string
/// });
///
/// assert_eq!(
///     Operational::<core::convert::Infallible>::from(error.clone()),
///     Operational::Message(error.to_string()),
/// );
/// ```
///
/// Const parameters and explicit bounds use bracketed token lists:
///
/// ```
/// #[derive(Debug, PartialEq, Eq)]
/// enum Fixed<const N: usize> { Bytes([u8; N]) }
/// thin_rust_error::variant_from!(impl [const N: usize] Fixed<N>
///     where [[u8; N]: AsRef<[u8]>] { Bytes([u8; N]) });
/// assert_eq!(Fixed::<3>::from([1, 2, 3]), Fixed::Bytes([1, 2, 3]));
/// ```
#[macro_export]
macro_rules! variant_from {
    (impl [$($parameters:tt)*] $type:ty where [$($bounds:tt)*] { $($items:tt)* }) => {
        $crate::variant_from!(@variants [<$($parameters)*>] [where $($bounds)*] $type { $($items)* });
    };
    (impl <$($parameter:ident),+ $(,)?> $type:ty { $($items:tt)* }) => {
        $crate::variant_from!(@variants [<$($parameter),+>] [] $type { $($items)* });
    };
    ($type:ty { $($items:tt)* }) => {
        $crate::variant_from!(@variants [] [] $type { $($items)* });
    };
    (@variants $parameters:tt $bounds:tt $type:ty {
        $variant:ident($($source:ty),+ $(,)?) via $convert:path
    }) => {
        $(
            $crate::variant_from!(@owned $parameters $bounds $type {
                $variant($source) via $convert
            });
        )*
    };
    (@variants $parameters:tt $bounds:tt $type:ty {
        $variant:ident($($source:ty),+ $(,)?) as $convert:path
    }) => {
        $(
            $crate::variant_from!(@render $parameters $bounds $type {
                $variant($source) as $convert
            });
        )+
    };
    (@variants $parameters:tt $bounds:tt $type:ty {
        $($variant:ident($source:ty)),+ $(,)?
    }) => {
        $(
            $crate::variant_from!(@wrap $parameters $bounds $type { $variant($source) });
        )+
    };
    (@owned [$($parameters:tt)*] [$($bounds:tt)*] $type:ty {
        $variant:ident($source:ty) via $convert:path
    }) => {
        impl $($parameters)* ::core::convert::From<$source> for $type $($bounds)* {
            fn from(value: $source) -> Self {
                Self::$variant($convert(value))
            }
        }
    };
    (@render [$($parameters:tt)*] [$($bounds:tt)*] $type:ty {
        $variant:ident($source:ty) as $convert:path
    }) => {
        impl $($parameters)* ::core::convert::From<$source> for $type $($bounds)* {
            fn from(value: $source) -> Self {
                Self::$variant($convert(&value))
            }
        }
    };
    (@wrap [$($parameters:tt)*] [$($bounds:tt)*] $type:ty { $variant:ident($source:ty) }) => {
        impl $($parameters)* ::core::convert::From<$source> for $type $($bounds)* {
            fn from(value: $source) -> Self {
                Self::$variant(value)
            }
        }
    };
}
