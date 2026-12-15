# .crd — credits file (opaque; not decoded)

| | |
|-|-|
| **Status** | Unknown (content not decoded). Only statistics and negative results are recorded. |
| **Provenance** | Bytes of all 6 `.crd` files; simple decoding hypotheses tested with inline scripts (see below). No documentation used. |
| **Files** | `data/Menu/credits.crd` in all three sets; `credits_ge.crd` in stock and GWX; `credits_fr.crd` in GWX. Stock 2, OAE 1, GWX 3 (6 total). |
| **OpenSH parser** | none: the credits page rolls OpenSH's own credits instead (`documentation/ui/screens.md`, "Credits page") |

## Layout

Nothing is known about an internal layout. Facts:

- All 6 files are **byte-identical**: size 5073 bytes, same SHA-1 prefix `e68d8f3b92`. The
  German/French variants (`_ge`, `_fr`) do not differ from the English file, so the blob is not
  per-language text (or the language is selected from elsewhere, e.g. from the menu text files in
  the same folder).
- No recognisable header, magic, text or length field. The first bytes are `ae 92 85 4a 39 b1
  17 db ...`; as a little-endian u32 the first word is 0x4A8592AE (about 1.25 billion, larger
  than the file), so it is not a length. The size is odd (5073 = 4 * 1268 + 1), so it is not a
  multiple of 2, 4, 8 or 16.
- Statistics of the byte stream: all 256 byte values occur (min 6, max 33 occurrences);
  Shannon entropy 7.96 bits/byte; chi-square against a uniform distribution 276 (expected
  about 255 +- 23 for random data, i.e. the file is consistent with uniform noise); each bit
  position is set 49-51 % of the time; serial (lag-1) correlation -5e-7; printable-ASCII
  fraction 37 % (what random bytes give, 95/256).
- Entropy per position class stays flat for strides 2, 3, 4 and 8 (7.6 to 7.9 bits, the
  expected values for 5073/stride samples), so no short repeating key is visible.

### Hypotheses tried (all negative)

| Hypothesis | Result |
|------------|--------|
| XOR with one constant byte (all 256) | no key gives more than 50 % printable output |
| XOR/subtract with the previous byte | printable fraction 37 %, same as raw |
| Repeating-key XOR, key length 1..1199 (autocorrelation of equal bytes at that lag) | no lag above chance; best lag 985 (0.81 % vs 0.39 % expected) vanishes at its multiples (1970, 2955, ...): noise |
| zlib stream, raw deflate, bzip2, lzma, starting at offsets 0..11 | none decompress |
| Rotation/bit-plane bias | all 8 bit planes balanced |

Conclusion: the data looks like the output of a strong stream cipher or of a compressor/cipher
combination; plain XOR, rotation, or standard compression containers are ruled out. With only
ciphertext and no known plaintext it cannot be decoded from the data alone.

## Stock vs OAE vs GWX

No differences: the same file, byte for byte, in every set and language.

## Open questions

- What the file contains: credits text (the extension and location suggest so) or something else.
- Whether the engine decodes it with a fixed key (the identical bytes across languages hint
  that text for other languages is stored elsewhere, e.g. the `*_menu.txt` files in the same folder, and
  that this blob may be a layout/scroll script).
- Possible next steps (black-box only): observe the credits screen in the original install and
  compare what is shown against the blob; check whether the menu text files hold the visible
  strings.
