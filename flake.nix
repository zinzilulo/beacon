{
  description = "Rust Shell";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.05";

  outputs =
    { self, nixpkgs }:
    let
      inherit (nixpkgs) lib;

      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];

      forAllSystems = f: lib.genAttrs systems f;

      buildSystem = "aarch64-darwin";

      buildPkgs = import nixpkgs {
        system = buildSystem;
      };

      targetPkgs = buildPkgs.pkgsCross.gnu64;
    in
    {
      packages.aarch64-darwin = {
        default = self.packages.aarch64-darwin.beacon-x86_64-linux-gnu;

        beacon-x86_64-linux-gnu = targetPkgs.callPackage ./. {
          inherit buildPkgs;
        };
      };

      devShells = forAllSystems (
        system:
        let
          pkgs = nixpkgs.legacyPackages.${system};
        in
        {
          default = pkgs.mkShell {
            buildInputs = [
              pkgs.rustc
              pkgs.cargo
              pkgs.rustfmt
              pkgs.clippy
            ];

            shellHook = ''
              echo "Rust Shell"
              rustc --version
              cargo --version
            '';
          };
        }
      );
    };
}
