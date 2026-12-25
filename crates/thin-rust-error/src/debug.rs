// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! A `Debug` implementation that shows some fields and marks the rest.

/// Implement [`Debug`](core::fmt::Debug) for a type as its name, the listed
/// fields and then `..`.
///
/// [`Error`](core::error::Error) requires `Debug` of every error type, and an
/// error can hold a field that must not be printed or has no `Debug` of its
/// own, such as a secret, a closure or a writer. List the fields that
/// identify the value. The others are left out, and the `..` says that
/// something is: `Refused { limit: 8, .. }`. The marker is always there, also
/// when every field is listed.
///
/// The invocation names the type and then the fields in the order to show them,
/// none included. A type with parameters states them with their bounds in
/// brackets before its name and passes them on after it. An attribute before the
/// type goes to the generated `fmt`, for example a comment on why a field is
/// left out.
///
/// Each listed field must implement `Debug` and be [`Sized`], so a field of
/// type `str` or `[u8]` can only be left out. A listed field has a name and
/// exists on every value, so a list names the fields of a struct with named
/// fields. A tuple struct and an enum take an empty list.
///
/// Each argument that follows the name of the type is one token, or one group
/// in parentheses, brackets or braces, or a lifetime: `U<T>`, `U<'a, u8>` and
/// `U<(Vec<T>)>` are accepted, `U<Vec<T>>`, `U<&'static str>` and
/// `U<core::primitive::u8>` are not. A type alias gives a concrete argument
/// one name. The expansion names items of `core` alone, allocates nothing and
/// follows the alternate form `{:#?}`.
///
/// ```
/// struct Refused<'input, F> {
///     name: &'input str,
///     limit: usize,
///     retry: F,
/// }
///
/// thin_rust_error::debug_non_exhaustive!(
///     /// The closure has no `Debug`.
///     ['input, F] Refused<'input, F> { name, limit }
/// );
///
/// let refused = Refused { name: "frame", limit: 8, retry: || 9 };
/// assert_eq!(format!("{refused:?}"), r#"Refused { name: "frame", limit: 8, .. }"#);
/// assert_eq!((refused.retry)(), 9);
///
/// struct Key([u8; 2]);
///
/// thin_rust_error::debug_non_exhaustive!(Key {});
///
/// let key = Key([1, 2]);
/// assert_eq!(format!("{key:?}"), "Key { .. }");
/// assert_eq!(key.0, [1, 2]);
/// ```
#[macro_export]
macro_rules! debug_non_exhaustive {
    (
        $(#[$meta:meta])*
        $([$($generics:tt)*])? $name:ident $(<$($arg:tt),+>)? { $($field:ident),* $(,)? }
    ) => {
        impl $(<$($generics)*>)? ::core::fmt::Debug for $name $(<$($arg),+>)? {
            $(#[$meta])*
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                f.debug_struct(::core::stringify!($name))
                    $(.field(::core::stringify!($field), &self.$field))*
                    .finish_non_exhaustive()
            }
        }
    };
}
