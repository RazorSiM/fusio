{
  description = "Fusio: design mechanical keycaps in plain text";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
      ];
      each = make: nixpkgs.lib.genAttrs systems (system: make nixpkgs.legacyPackages.${system});
    in
    {
      packages = each (pkgs: rec {
        fusio = pkgs.callPackage ./nix/package.nix { };
        default = fusio;
      });

      overlays.default = final: _: {
        fusio = final.callPackage ./nix/package.nix { };
      };

      checks = each (pkgs: {
        inherit (self.packages.${pkgs.stdenv.hostPlatform.system}) fusio;
      });
    };
}
