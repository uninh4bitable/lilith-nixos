# Gallant Raster Term, the typeface of the desktop.
{ lib, stdenvNoCC, fetchFromGitHub }:
stdenvNoCC.mkDerivation {
  pname = "gallant-raster-term";
  version = "0-ed9de4d";
  src = fetchFromGitHub {
    owner = "NanoBillion";
    repo = "gallant";
    rev = "ed9de4dfe047322d181618ed68a485ce8fa153e3";
    hash = "sha256-TGhT1NzSfDQPFCEySRGwINnKCPCbapMnVc3JitfX08w=";
  };
  dontBuild = true;
  installPhase = ''
    install -Dm644 gallant.ttf $out/share/fonts/truetype/GallantRasterTerm.ttf
    install -Dm644 LICENSE $out/share/licenses/gallant/LICENSE
  '';
  meta.license = lib.licenses.bsd2;
}
