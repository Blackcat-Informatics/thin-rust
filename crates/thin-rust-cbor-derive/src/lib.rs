// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Derive typed CBOR for named records and explicitly numbered unit enums.
//! Select a representation with `#[cbor(array)]`, `#[cbor(map)]` or `#[cbor(index)]`.
//! Give every map field and enum variant one unsigned integer label.
//!
//! A label has one meaning in a map.
//! ```compile_fail
//! #[derive(thin_rust_cbor_derive::Encode)]
//! #[cbor(map)]
//! struct Bad { #[cbor(1)] a:u8, #[cbor(1)] b:u8 }
//! ```
//! Array fields cannot also have map labels.
//! ```compile_fail
//! #[derive(thin_rust_cbor_derive::Decode)]
//! #[cbor(array)]
//! struct Bad { #[cbor(1)] a:u8 }
//! ```
#![forbid(unsafe_code)]
use proc_macro::{Delimiter, TokenStream, TokenTree};
use std::fmt::Write as _;
use std::iter::Peekable;

type Tokens = Peekable<proc_macro::token_stream::IntoIter>;

/// Derive event emission for an explicitly represented value.
#[proc_macro_derive(Encode, attributes(cbor))]
#[expect(
    non_snake_case,
    reason = "match the derive name in the static provider index"
)]
pub fn Encode(input: TokenStream) -> TokenStream {
    expand(input, true)
}
/// Derive checked decoding for an explicitly represented value.
#[proc_macro_derive(Decode, attributes(cbor))]
#[expect(
    non_snake_case,
    reason = "match the derive name in the static provider index"
)]
pub fn Decode(input: TokenStream) -> TokenStream {
    expand(input, false)
}

#[expect(
    clippy::expect_used,
    reason = "a quoted diagnostic literal always forms a token stream"
)]
fn expand(input: TokenStream, writing: bool) -> TokenStream {
    match parse(input)
        .map(|model| model.render(writing))
        .and_then(|code| {
            code.parse()
                .map_err(|_invalid| "invalid CBOR representation")
        }) {
        Ok(output) => output,
        Err(reason) => format!("compile_error!({reason:?});")
            .parse()
            .expect("literal diagnostic"),
    }
}
fn punct(token: &TokenTree, value: char) -> bool {
    matches!(token,TokenTree::Punct(p) if p.as_char()==value)
}

fn attributes(tokens: &mut Tokens) -> Result<Option<String>, &'static str> {
    let mut value = None;
    while tokens.peek().is_some_and(|token| punct(token, '#')) {
        tokens.next();
        let Some(TokenTree::Group(attr)) = tokens.next() else {
            return Err("expected an attribute");
        };
        let mut it = attr.stream().into_iter();
        if it.next().is_none_or(|token| token.to_string() != "cbor") {
            continue;
        }
        let Some(TokenTree::Group(arg)) = it.next() else {
            return Err("expected cbor(...)");
        };
        if arg.delimiter() != Delimiter::Parenthesis || value.is_some() || it.next().is_some() {
            return Err("expected one CBOR attribute");
        }
        value = Some(arg.stream().to_string());
    }
    if tokens
        .peek()
        .is_some_and(|token| token.to_string() == "pub")
    {
        tokens.next();
        if matches!(tokens.peek(),Some(TokenTree::Group(g)) if g.delimiter()==Delimiter::Parenthesis)
        {
            tokens.next();
        }
    }
    Ok(value)
}

struct Model {
    name: String,
    lifetime: String,
    repr: String,
    fields: Vec<(String, u64)>,
}
fn parse(input: TokenStream) -> Result<Model, &'static str> {
    let mut tokens = input.into_iter().peekable();
    let repr = attributes(&mut tokens)?.ok_or("specify cbor(array), cbor(map) or cbor(index)")?;
    let kind = tokens.next().ok_or("missing item")?.to_string();
    if !matches!(
        (kind.as_str(), repr.as_str()),
        ("struct", "map" | "array") | ("enum", "index")
    ) {
        return Err("expected a map or array record, or an index enum");
    }
    let name = tokens.next().ok_or("missing name")?.to_string();
    let lifetime = borrow(&mut tokens)?;
    let Some(TokenTree::Group(body)) = tokens.next() else {
        return Err("expected a braced item");
    };
    if body.delimiter() != Delimiter::Brace || tokens.next().is_some() {
        return Err("unsupported item shape");
    }
    let mut fields = Vec::new();
    let mut items = body.stream().into_iter().peekable();
    while items.peek().is_some() {
        let attr = attributes(&mut items)?;
        let label = if repr == "array" {
            if attr.is_some() {
                return Err("array fields take no labels");
            }
            fields.len() as u64
        } else {
            attr.ok_or("missing CBOR label")?
                .parse::<u64>()
                .map_err(|_error| "expected a decimal unsigned CBOR label")?
        };
        if fields.iter().any(|(_, n)| *n == label) {
            return Err("duplicate CBOR label");
        }
        let Some(TokenTree::Ident(field)) = items.next() else {
            return Err("expected a name");
        };
        fields.push((field.to_string(), label));
        if repr == "index" {
            if items.next().is_some_and(|t| !punct(&t, ',')) {
                return Err("only unit variants are supported");
            }
        } else {
            if !items.next().is_some_and(|t| punct(&t, ':')) {
                return Err("expected named fields");
            }
            let mut depth = 0usize;
            for token in items.by_ref() {
                if punct(&token, '<') {
                    depth += 1;
                }
                if punct(&token, '>') {
                    depth = depth.saturating_sub(1);
                }
                if depth == 0 && punct(&token, ',') {
                    break;
                }
            }
        }
    }
    if fields.is_empty() {
        return Err("at least one field or variant is required");
    }
    fields.sort_unstable_by_key(|pair| pair.1);
    Ok(Model {
        name,
        lifetime,
        repr,
        fields,
    })
}

impl Model {
    #[expect(
        clippy::expect_used,
        reason = "formatting strings and numeric labels into String cannot refuse output"
    )]
    fn write_body(&self, head: &str) -> String {
        let mut body = String::new();
        let n = self.fields.len();
        let map = self.repr == "map";
        if self.repr == "index" {
            body.push_str("let label=match self{");
            for (field, label) in &self.fields {
                write!(body, "Self::{field}=>{label}u64,").expect("string");
            }
            body.push_str("};c::Encode::encode(&label,w)");
        } else {
            write!(
                body,
                "w.event(&c::Event::{head}(::core::option::Option::Some({n})))?;"
            )
            .expect("string");
            for (field, label) in &self.fields {
                if map {
                    write!(body, "w.event(&c::Event::Unsigned({label}))?;").expect("string");
                }
                write!(body, "c::Encode::encode(&self.{field},w)?;").expect("string");
            }
            body.push_str("w.event(&c::Event::End)");
        }
        body
    }
    #[expect(
        clippy::expect_used,
        reason = "formatting strings and numeric labels into String cannot refuse output"
    )]
    fn render(&self, writing: bool) -> String {
        let mut body = String::new();
        let name = &self.name;
        let generics = if self.lifetime.is_empty() {
            String::new()
        } else {
            format!("<{}>", self.lifetime)
        };
        let life = if self.lifetime.is_empty() {
            "'__input"
        } else {
            &self.lifetime
        };
        let n = self.fields.len();
        let map = self.repr == "map";
        let head = if map { "BeginMap" } else { "BeginArray" };
        if writing {
            let body = self.write_body(head);
            format!("impl{generics} ::thin_rust_cbor_typed::Encode for {name}{generics} {{
                fn encode<__Store: ::thin_rust_cbor_typed::Storage>(&self,w:&mut ::thin_rust_cbor_typed::Writer<'_,__Store>)->::core::result::Result<(),::thin_rust_cbor_typed::Error>{{
                use ::thin_rust_cbor_typed as c; {body} }} }}")
        } else {
            if self.repr == "index" {
                body.push_str(
                    "let at=r.position();match <::core::primitive::u64 as c::Decode>::decode(r)?{",
                );
                for (field, label) in &self.fields {
                    write!(body, "{label}=>::core::result::Result::Ok(Self::{field}),")
                        .expect("string");
                }
                body.push_str("_=>::core::result::Result::Err(c::mismatch(at))}");
            } else {
                write!(
                    body,
                    "c::require(r,c::Event::{head}(::core::option::Option::Some({n})))?;"
                )
                .expect("string");
                for (_, label) in &self.fields {
                    if map {
                        write!(body, "let mut v{label}=::core::option::Option::None;")
                            .expect("string");
                    } else {
                        write!(body, "let v{label}=c::Decode::decode(r)?;").expect("string");
                    }
                }
                if map {
                    write!(body,"for _ in 0..{n}{{let at=r.position();match <::core::primitive::u64 as c::Decode>::decode(r)?{{").expect("string");
                    for (_, label) in &self.fields {
                        write!(
                            body,
                            "{label} if v{label}.is_none()=>v{label}=::core::option::Option::Some(c::Decode::decode(r)?),"
                        )
                        .expect("string");
                    }
                    body.push_str("_=>return ::core::result::Result::Err(c::mismatch(at))}}");
                }
                body.push_str("c::require(r,c::Event::End)?;::core::result::Result::Ok(Self{");
                for (field, label) in &self.fields {
                    write!(body, "{field}:v{label}").expect("string");
                    if map {
                        body.push_str(".ok_or_else(||c::mismatch(r.position()))?");
                    }
                    body.push(',');
                }
                body.push_str("})");
            }
            format!("impl<{life}> ::thin_rust_cbor_typed::Decode<{life}> for {name}{generics} {{
                fn decode<__Store: ::thin_rust_cbor_typed::Storage>(r:&mut ::thin_rust_cbor_typed::Reader<{life},__Store>)->::core::result::Result<Self,::thin_rust_cbor_typed::Error>{{
                use ::thin_rust_cbor_typed as c; {body} }} }}")
        }
    }
}

fn borrow(tokens: &mut Tokens) -> Result<String, &'static str> {
    let mut lifetime = String::new();
    if tokens.peek().is_some_and(|t| punct(t, '<')) {
        if let (Some(a), Some(TokenTree::Ident(id)), Some(b)) =
            (tokens.nth(1), tokens.next(), tokens.next())
            && punct(&a, '\'')
            && punct(&b, '>')
        {
            lifetime = format!("'{id}");
        } else {
            return Err("only one borrowing lifetime is supported");
        }
    }
    Ok(lifetime)
}
