<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-x509

A strict reader of X.509 certificates in DER, as
[RFC 5280](https://www.rfc-editor.org/rfc/rfc5280) profiles them. It reads one
certificate, or a chain of up to 8, and gives a verifier the exact bytes that were
signed, the public key, the signature and the fields that decide trust. It
refuses everything else with a typed error that carries the byte offset.

The only dependency is `thin-rust-error`. The crate links `core` only,
allocates nothing, has no unsafe code and builds for `wasm32-unknown-unknown`.

```toml
[dependencies]
thin-rust-x509 = "0.1.0"
```

## Example

```rust
use thin_rust_x509::{AttributeKind, Certificate, CertificateError};

fn organization(der: &[u8]) -> Result<Option<&str>, CertificateError> {
    let certificate = Certificate::parse(der)?;
    for attribute in certificate.subject().attributes() {
        let attribute = attribute?;
        if attribute.kind == AttributeKind::OrganizationName {
            return Ok(Some(attribute.text));
        }
    }
    Ok(None)
}

// An indefinite length is BER, so the length byte is refused.
let refused = organization(&[0x30, 0x80, 0x00, 0x00]);
assert_eq!(refused, Err(CertificateError::Malformed { offset: 1 }));
```

The [portable example](examples/thin-rust-x509-portable.rs) reads a chain and every
kind of field.

## What it reads

| Field | Item | Accepted |
| --- | --- | --- |
| Whole certificate, signed part | `der`, `tbs` | The bytes of the input, unchanged |
| Serial number | `serial` | At most 20 bytes, minimal, not negative |
| Signature | `signature_algorithm`, `signature` | ECDSA with SHA-256, SHA-384 or SHA-512 |
| Public key | `public_key` | An uncompressed point on P-256, P-384 or P-521 |
| Subject and issuer | `subject`, `issuer` | Country, organization, organization identifier and common name, as `UTF8String`, `PrintableString` or `IA5String` |
| Validity | `validity` | `UTCTime` to 2049, `GeneralizedTime` from 2050, in seconds and UTC |
| Extensions | `basic_constraints`, `key_usage`, `subject_alt_names` | Decoded; alternative names that are not DNS names give their tag |
| Statements of [RFC 3739](https://www.rfc-editor.org/rfc/rfc3739) | `qc_statements` | Each statement gives its identifier and its raw information; `QcType` of ETSI EN 319 412-5 also gives its types |

Name attributes of other types, and other extensions that are not critical, are
checked as DER and skipped. A critical extension that is not in the table is
refused, `extendedKeyUsage` included. A critical `qcStatements` is refused too,
because each of its statements is then critical and the reader decodes `QcType` alone.

In the information of another statement the reader checks the tags and lengths at
every level, the form of each universal type and the value of each boolean, integer,
enumeration, null, bit string and object identifier. Strings, times and set order
depend on the syntax of the statement and stay with the caller. Information nested
more than 8 deep, or with a tag number of 31 or more, is refused.

## What it refuses

- BER: indefinite and non-minimal lengths, integers and identifiers that are not
  minimal, booleans other than `0xff`, a default value that is written out and a
  set that is out of order.
- Bytes after the certificate or after the last field of any part of it.
- Versions other than 3. A missing version reports the offset where it belongs.
- A signature algorithm in the signed part that differs from the outer one.
- Unique identifiers, a repeated extension, more than 32 extensions, a
  certificate over 16 KiB and a chain over 8 certificates.

PEM text is not read. Decode it first.

## Check the role of a certificate

ETSI TS 119 412-6 requires a provider of person identification data to have the type
`QC_TYPE_PID` in its certificate, and a wallet provider to have `QC_TYPE_WALLET`.
A certificate with a malformed statement is refused when it is parsed, so a missing
type means that the certificate does not declare it.

```rust
use thin_rust_x509::{Certificate, CertificateError};

fn declares(certificate: &Certificate<'_>, wanted: &[u8]) -> Result<bool, CertificateError> {
    let Some(statements) = certificate.qc_statements() else {
        return Ok(false);
    };
    for statement in &statements {
        let Some(types) = statement?.types() else {
            continue;
        };
        for declared in &types {
            if declared? == wanted {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
```

## What stays with the caller

The reader makes no trust decision. It does not verify a signature, compare the
validity with a clock, match a host name or link a chain. It checks the length
and the form of a public key, not that the point is on its curve. The signature
is returned as its bytes and is not checked as a pair of integers.

`thin-rust-ecdsa` verifies the three curves: P-256 with SHA-256, P-384 with SHA-384 and
P-521 with SHA-512. Its `p384` and `p521` modules take the point of the subject public
key and the signature as the certificate holds them. For P-256 the caller forms the
compressed point and joins the two integers of the signature.

## License

`MIT OR Apache-2.0 OR MulanPSL-2.0` for the crate and for the code examples
in its documents. The three complete license texts accompany the crate.
