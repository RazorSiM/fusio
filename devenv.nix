{ pkgs, ... }:

{
  # Rust toolchain for building Fusio (fusio-core + fusio CLI).
  # C/C++ build tools (cmake, gcc, pkg-config) are included for compiling Manifold FFI
  # statically into the binary.
  languages.rust.enable = true;

  packages = [
    pkgs.cmake      # static C++ Manifold build for compound keycap booleans
    pkgs.pkg-config # native build discovery
    pkgs.git-lfs    # bundled OFL font binaries
    pkgs.libavif    # optional: 10-bit 4:4:4 AVIF export (`fusio web`)
  ];

  enterShell = ''
    command -v blender >/dev/null || echo "note: blender not on PATH (optional; only needed for backends/blender Cycles renders)"
  '';

  enterTest = ''
    rustc --version
    cargo --version
    clippy-driver --version
    rustfmt --version
    cmake --version
    git lfs version
    avifenc --version
  '';
}
