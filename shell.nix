{ pkgs ? import <nixpkgs> { } }:
pkgs.mkShell {
  nativeBuildInputs = with pkgs.buildPackages; [
    pkg-config
    gtk4
    gtk4-layer-shell
    libpulseaudio
    llvmPackages.llvm
    llvmPackages.clang
    llvmPackages.libclang
    udev
    openssl
  ];
  buildInputs = with pkgs; [
    darkman
  ];
  shellHook = ''
    export LIBCLANG_PATH="${pkgs.llvmPackages.libclang.lib}/lib"
    export PKG_CONFIG_PATH="$PKG_CONFIG_PATH:${pkgs.wireplumber.dev}/lib/pkgconfig"
    echo "
      set auto-load safe-path /
      set debug-file-directory ${pkgs.gtk4.debug}/lib/debug/
    " > .gdbinit
  '';

  env = {
    # rust-analyser has issues with some proc-macros without this
    RUST_ANALYZER_USE_POSTCARD = 1;
    # full backtraces to make debugging easier
    RUST_BACKTRACE = 1;
  };
}
