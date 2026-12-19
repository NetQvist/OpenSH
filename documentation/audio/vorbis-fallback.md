# Audio: Vorbis decoder fallback

## Vorbis decoder fallback

`lewton` decodes every Vorbis file in the stock and OAE sets and all but one in GWX: a German
speech file at the speech folder's root fails with "Vorbis bitstream header decode problem".
Its Ogg framing, identification and comment headers are ordinary and the setup header (3.9 KB,
44 codebooks, 2 floor-1 configs, 2 residue-2, 2 mappings, 2 modes) parses cleanly to its
framing bit by an independent reader, so the stream is valid; the refusal is `lewton`'s
setup-header strictness (the file uses many sparse codebooks, one ordered lookup codebook and
an unusual value range, any of which its checker may reject). Fix: `pcm::decode_vorbis` and
`stream::open_source` retry a refused stream with `symphonia`'s Vorbis decoder
(`mp3::Mp3Reader::vorbis`, features `ogg` and `vorbis` on the crate dependency); all other files
still go through `lewton` unchanged. A scan of every .ogg/.wav in the three sets finds no other
failure (stock 19412, OAE 10340, GWX 19499 files, all decoding now; before the fix GWX had the one failure).

Why both decoders stay: `symphonia` alone opens and decodes every .ogg of the three sets
(stock 19 189, OAE 10 011, GWX 19 230), but not to the same samples. It does not cut the last
packet to the stream's final granule position, so nearly every file comes out a few hundred
to about two thousand samples longer (padding at the end: a gap at every `LOOP` music seam
and speech that ends late), and on a chained GWX gramophone record it plays every logical
stream where `lewton` stops after the first (4× the length). Only 111 / 97 / 118 files per set
come out the same length. Dropping `lewton` would need our own end trimming to the granule
position first; until then `lewton` decodes and `symphonia` is only the fallback.
