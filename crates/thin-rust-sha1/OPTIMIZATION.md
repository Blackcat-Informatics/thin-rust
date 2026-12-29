<!-- SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc. -->
<!-- SPDX-License-Identifier: CC-BY-4.0 -->

# thin-rust-sha1

Check batches of legacy SHA-1 digests in caller storage.

Use `digest_many_into` when independent input slices and output slots are
available together. For records with a long shared prefix, clone the state
after the prefix and finish each suffix separately.

See the [measurements and trade-offs](OPTIMIZATIONS.md).
