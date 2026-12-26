# Prepared-dialogue test fixture

This original line, “Take the spare key.”, was synthesized offline with the
stock Carnegie Mellon Flite AWB voice. The audio and phone timing came from the
same utterance: the native waveform from Flite and each end time from its Segment
relation. The 16 kHz boundaries were rounded to sample indices and multiplied by
three. Only the final pause was bounded to the actual rendered waveform. The
audio was resampled to 48 kHz and stored as little-endian mono PCM16. No voice
model or source recording is included. Flite and the preparation tools are not
runtime/build dependencies of the native import feature.

The alignment is supplied test input, not the result of an aligner built into
Sculta. These files exercise real alternate speech and mouth movement while the
sealed default dialogue remains unchanged.
