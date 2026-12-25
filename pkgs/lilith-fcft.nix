# The symbols of Lilith need plain glyphs only: no grapheme or run shaping, so no harfbuzz.
{ fcft }: fcft.override { withShapingTypes = [ ]; }
