# The files of the desktop (src/config, src/home) with the paths of this system instead of Arch's.
{ lib, stdenvNoCC, lilith, adwaita-icon-theme, qt6Packages, oh-my-zsh
, zsh-autosuggestions, zsh-history-substring-search, zsh-syntax-highlighting }:
let
  egl = "/run/opengl-driver/share/glvnd/egl_vendor.d";
  # The same program, with the right to be served first by the GPU (modules/desktop.nix).
  wrapped = "/run/wrappers/bin/lilith";
in
stdenvNoCC.mkDerivation {
  pname = "birthday-config";
  version = "1";
  src = lib.fileset.toSource {
    root = ../src;
    fileset = lib.fileset.unions [ ../src/config ../src/home ../src/seed ../src/scripts/parasite.sh ];
  };
  dontConfigure = true;
  dontBuild = true;
  # `#!/usr/bin/env` works here, and python3 and bash come from the system: nothing to rewrite.
  dontPatchShebangs = true;
  postPatch = ''
    substituteInPlace config/lilith/session.sh \
      --replace-fail '$HOME/.local/opt/lilith' '${lilith}' \
      --replace-fail /usr/share/glvnd/egl_vendor.d ${egl} \
      --replace-fail 'exec "$PREFIX/bin/lilith"' 'exec "$([ -x ${wrapped} ] && echo ${wrapped} || echo "$PREFIX/bin/lilith")"'
    substituteInPlace config/birthday/shell/scripts/screen-recorder.py --replace-fail /usr/share/glvnd/egl_vendor.d ${egl}
    substituteInPlace config/birthday/shell/scripts/apply-app-theme.py --replace-fail /usr/share/icons ${adwaita-icon-theme}/share/icons
    substituteInPlace config/qt6ct/qt6ct.conf --replace-fail /usr/share/qt6ct ${qt6Packages.qt6ct}/share/qt6ct
    substituteInPlace home/.zshrc --replace-fail '$HOME/.oh-my-zsh' ${oh-my-zsh}/share/oh-my-zsh
    substituteInPlace config/zsh/birthday.zsh \
      --replace-fail '/usr/share/zsh/plugins/$name/$name.zsh' '$PLUGINS/$name.zsh' \
      --replace-fail '  local name' "  local name PLUGINS=$out/zsh-plugins"
  '';
  installPhase = ''
    runHook preInstall
    mkdir -p $out/zsh-plugins
    cp -r config home seed scripts $out/
    for p in ${zsh-autosuggestions} ${zsh-history-substring-search} ${zsh-syntax-highlighting}; do
      f=$(find $p/share -name 'zsh-autosuggestions.zsh' -o -name 'zsh-history-substring-search.zsh' -o -name 'zsh-syntax-highlighting.zsh' | head -n1)
      ln -s "$f" $out/zsh-plugins/
    done
    [ "$(ls $out/zsh-plugins | wc -l)" = 3 ]
    runHook postInstall
  '';
  meta.license = lib.licenses.mit;
}
