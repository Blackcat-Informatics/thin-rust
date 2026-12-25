// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Macros that write the inspection and the source chain of an error.

/// Implement the standard error source chain from single-field enum variants
/// or a native-cause accessor (`error_sources!(Type, native accessor)`). Other
/// enum variants have no underlying error. The original cause is borrowed
/// without rendering, cloning or type erasure beyond the Error trait.
/// Named fields and nested variants use `patterns Pattern => cause` arms.
#[macro_export]
macro_rules! error_sources {
    ($kind:ty, patterns $($pattern:pat => $cause:expr),+ $(,)?) => {
        impl ::core::error::Error for $kind {
            fn source(&self) -> Option<&(dyn ::core::error::Error + 'static)> {
                match self {
                    $($pattern => Some($cause),)+
                    _ => None,
                }
            }
        }
    };
    ($kind:ty, native $method:ident) => {
        impl ::core::error::Error for $kind {
            fn source(&self) -> Option<&(dyn ::core::error::Error + 'static)> {
                self.$method()
                    .map(|cause| cause as &dyn ::core::error::Error)
            }
        }
    };
    ($kind:ty, $($variant:ident),+ $(,)?) => {
        impl ::core::error::Error for $kind {
            fn source(&self) -> Option<&(dyn ::core::error::Error + 'static)> {
                match self {
                    $(Self::$variant(cause) => Some(cause),)+
                    _ => None,
                }
            }
        }
    };
}

/// Implement an enum's borrowed visitor through exhaustive producer patterns.
///
/// Use inside its [`StructuredError`](crate::StructuredError) impl.
/// Every variant and named/tuple field
/// must be listed; the grammar supplies no wildcard or rest pattern. New fields
/// or variants therefore require producer support at compilation, while a
/// consumer continues to handle the fixed [`ErrorValue`](crate::ErrorValue)
/// algebra. A field is
/// `"name" => Kind(value)`, `"name" => Absent`, or `"name" => List(iterator)`.
/// `Value(expression)` forwards an existing value, for example an optional
/// cause mapped to either `Cause` or `Absent`.
/// For a named struct, `@record self { all, physical, fields } => "code" { ... }`
/// checks its complete shape while expressions use its existing semantic
/// accessors. Encoded private fields need not be decoded a second time.
///
/// A producer cannot add a variant without exposing it:
///
/// ```compile_fail,E0004
/// use thin_rust_error::StructuredError;
/// pub enum Failure { Original, Added }
/// impl StructuredError for Failure {
///     thin_rust_error::error_visit! { Original => "original" {} }
/// }
/// ```
///
/// Nor can it add a named payload field without updating the visitor:
///
/// ```compile_fail
/// use thin_rust_error::StructuredError;
/// pub enum Failure { Refused { attempted: u128, limit: u128 } }
/// impl StructuredError for Failure {
///     thin_rust_error::error_visit! {
///         Refused { attempted } => "refused" { "attempted" => Unsigned(*attempted) }
///     }
/// }
/// ```
///
/// Structs must also account for every physical field:
///
/// ```compile_fail
/// use thin_rust_error::StructuredError;
/// pub struct Failure { attempted: u128, limit: u128 }
/// impl StructuredError for Failure {
///     thin_rust_error::error_visit! {
///         @record self { attempted } => "refused" {
///             "attempted" => Unsigned(self.attempted),
///         }
///     }
/// }
/// ```
///
/// Tuple owners likewise enumerate their complete physical shape:
///
/// ```compile_fail
/// use thin_rust_error::StructuredError;
/// pub struct Owner(u64, u64);
/// impl StructuredError for Owner {
///     thin_rust_error::error_visit! {
///         @tuple self (value) => "owner" { "value" => Unsigned(u128::from(*value)) }
///     }
/// }
/// ```
#[macro_export]
macro_rules! error_visit {
    (
        @tuple $this:ident ($($member:ident),* $(,)?) => $code:literal {
            $($field:literal => $kind:ident $(($value:expr))?),* $(,)?
        }
    ) => {
        fn visit<'error>(
            &'error $this,
            visitor: &mut dyn $crate::ErrorVisitor<'error>,
        ) {
            // Bind the complete shape, as for named records and enum variants.
            let Self($($member),*) = $this;
            visitor.variant($code);
            $(
                if visitor.is_stopped() {
                    return;
                }
                $crate::error_visit!(@field visitor, $field, $kind $(($value))?);
            )*
        }
    };
    (
        @record $this:ident { $($member:ident),* $(,)? } => $code:literal {
            $($field:literal => $kind:ident $(($value:expr))?),* $(,)?
        }
    ) => {
        fn visit<'error>(
            &'error $this,
            visitor: &mut dyn $crate::ErrorVisitor<'error>,
        ) {
            // Check the complete physical shape, while semantic accessors can
            // decode private representations without duplicating their logic.
            let Self { $($member: _),* } = $this;
            visitor.variant($code);
            $(
                if visitor.is_stopped() {
                    return;
                }
                $crate::error_visit!(@field visitor, $field, $kind $(($value))?);
            )*
        }
    };
    (
        $(
            $variant:ident
            $({ $($named:ident),* $(,)? })?
            $(($($tuple:ident),* $(,)?))?
            => $code:literal {
                $($field:literal => $kind:ident $(($value:expr))?),* $(,)?
            }
        ),* $(,)?
    ) => {
        fn visit<'error>(
            &'error self,
            visitor: &mut dyn $crate::ErrorVisitor<'error>,
        ) {
            match self {
                $(Self::$variant $({ $($named),* })? $(($($tuple),*))? => {
                    visitor.variant($code);
                    $(
                        if visitor.is_stopped() {
                            return;
                        }
                        $crate::error_visit!(@field visitor, $field, $kind $(($value))?);
                    )*
                }),*
            }
        }
    };
    (@field $visitor:ident, $field:literal, List($value:expr)) => {
        $crate::visit_list($visitor, Some($field), $value)
    };
    (@field $visitor:ident, $field:literal, Value($value:expr)) => {
        $visitor.value(Some($field), $value)
    };
    (@field $visitor:ident, $field:literal, $kind:ident $(($value:expr))?) => {
        $visitor.value(Some($field), $crate::ErrorValue::$kind $(($value))?)
    };
}
