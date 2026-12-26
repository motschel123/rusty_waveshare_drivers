{
  description = "Rust driver for the Waveshare 13.3inch e-Paper HAT (K), with a command line tool and Python and C support";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      inherit (nixpkgs) lib;
      # The panel needs a Raspberry Pi. Previews work on all of these.
      systems = [
        "aarch64-linux"
        "x86_64-linux"
        "aarch64-darwin"
      ];
      forAllSystems = f: lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      # Adds `epaper` and `python3Packages.epaper`.
      overlays.default = final: prev: {
        epaper = final.callPackage ./nix/package.nix { };
        pythonPackagesExtensions = prev.pythonPackagesExtensions ++ [
          (pythonFinal: _: {
            epaper = pythonFinal.callPackage ./nix/python.nix { inherit (final) epaper; };
          })
        ];
      };

      packages = forAllSystems (
        pkgs:
        let
          extended = pkgs.extend self.overlays.default;
        in
        {
          default = extended.epaper;
          inherit (extended) epaper;
          python-epaper = extended.python3Packages.epaper;
        }
      );

      nixosModules.default = {
        imports = [ ./nix/module.nix ];
        nixpkgs.overlays = [ self.overlays.default ];
      };

      checks = forAllSystems (
        pkgs: removeAttrs self.packages.${pkgs.stdenv.hostPlatform.system} [ "default" ]
      );

      formatter = forAllSystems (pkgs: pkgs.nixfmt);
    };
}
