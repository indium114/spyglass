{
  description = "rust devshell and package, created by scaffolder";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    naersk = {
      url = "github:nix-community/naersk";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      flake-utils,
      naersk,
    }:
    flake-utils.lib.eachDefaultSystem (
      system:
      let
        pkgs = import nixpkgs { inherit system; };

        naersk' = pkgs.callPackage naersk { };
      in
      {
        devShells.default = pkgs.mkShell {
          name = "rust-devshell";

          packages = with pkgs; [
            cargo
            rustc
            rustfmt
            rust-analyzer
            clippy
            pkg-config
            chafa
            glib
            cliphist
          ];
        };

        packages.spyglass = pkgs.callPackage ./package.nix {
          inherit pkgs;
          naersk = naersk';
        };

        packages.default = self.packages.${system}.spyglass;

        apps.spyglass = {
          type = "app";
          program = "${self.packages.${pkgs.stdenv.hostPlatform.system}.spyglass}/bin/spyglass";
        };

        apps.default = self.apps.${system}.spyglass;
      }
    );
}
