{
  buildPkgs,
  stdenv,
  pkgsStatic,
  openssl,
  pkg-config,
  rustPlatform,
}:
rustPlatform.buildRustPackage {
  name = "beacon";
  src = ./.;
  preBuild = ''
    export LIBRARY_PATH="${buildPkgs.libiconv}/lib:$LIBRARY_PATH"
  '';
  nativeBuildInputs = [
    openssl
    pkg-config
  ];
  buildInputs = [
    stdenv.cc.libc.static
    pkgsStatic.openssl.dev
  ];
  cargoLock.lockFile = ./Cargo.lock;
  RUSTFLAGS = [
    "-C"
    "target-feature=+crt-static"
  ];
  OPENSSL_STATIC = "1";
}
