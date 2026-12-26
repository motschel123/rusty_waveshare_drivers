{
  lib,
  stdenv,
  rustPlatform,
  fixDarwinDylibNames,
}:

let
  root = ../.;
  cargoToml = lib.importTOML ../epaper/Cargo.toml;
in
rustPlatform.buildRustPackage {
  pname = "epaper";
  inherit (cargoToml.package) version;

  # Leaves out the e-Paper submodule, which only the tests of the driver need.
  src = lib.fileset.toSource {
    inherit root;
    fileset = lib.fileset.unions [
      ../Cargo.lock
      ../Cargo.toml
      ../LICENSE
      ../LICENSE-WAVESHARE
      ../epaper
      ../examples
      ../src
      ../tools
    ];
  };
  cargoLock.lockFile = ../Cargo.lock;

  # Lets C programs on a Mac find the library.
  nativeBuildInputs = lib.optional stdenv.hostPlatform.isDarwin fixDarwinDylibNames;

  cargoBuildFlags = [ "--package=epaper" ];
  cargoTestFlags = [ "--package=epaper" ];

  postInstall = ''
    install -Dm644 epaper/include/epaper.h -t $out/include
    install -Dm644 LICENSE LICENSE-WAVESHARE -t $out/share/doc/epaper
  '';

  meta = {
    inherit (cargoToml.package) description;
    homepage = "https://github.com/motschel123/rusty_waveshare_drivers";
    license = with lib.licenses; [
      gpl3Plus
      mit # The parts ported from Waveshare's library
    ];
    mainProgram = "epaper";
  };
}
