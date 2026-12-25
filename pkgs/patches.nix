# The *.patch files of a folder, in the order of their numbers.
{ lib }: dir:
map (name: dir + "/${name}") (
  lib.sort lib.lessThan (
    lib.filter (lib.hasSuffix ".patch") (lib.attrNames (builtins.readDir dir))
  )
)
