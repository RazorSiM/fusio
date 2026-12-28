{
  lib,
  stdenv,
  rustPlatform,
  fetchFromGitHub,
  cmake,
}:

let
  # The build script of manifold3d-sys would clone this, and a Nix build has no network. It is built
  # as that script does it. The version has to be the one that the script names: see preBuild.
  manifold = stdenv.mkDerivation (self: {
    pname = "manifold-static";
    version = "4.0.0";

    src = fetchFromGitHub {
      owner = "elalish";
      repo = "manifold";
      tag = "v${self.version}";
      hash = "sha256-YY23KZNF4xT//RcO8Mp/r7IDf95frtY21TdXU6ClO+g=";
    };

    nativeBuildInputs = [ cmake ];

    cmakeFlags = [
      (lib.cmakeBool "BUILD_SHARED_LIBS" false)
      (lib.cmakeBool "CMAKE_POSITION_INDEPENDENT_CODE" true)
      (lib.cmakeBool "MANIFOLD_CBIND" true)
      (lib.cmakeBool "MANIFOLD_JSBIND" false)
      (lib.cmakeBool "MANIFOLD_PAR" false)
      (lib.cmakeBool "MANIFOLD_PYBIND" false)
      (lib.cmakeBool "MANIFOLD_TEST" false)
    ];
  });
in
rustPlatform.buildRustPackage {
  pname = "fusio";
  inherit ((lib.importTOML ../Cargo.toml).workspace.package) version;

  # What the program is made of. `fusio guide` has the documents, but not their pictures.
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.lock
      ../Cargo.toml
      ../LICENSE
      ../NOTICE
      ../assets
      ../backends
      ../crates
      (lib.fileset.fileFilter (file: file.hasExt "md") ../docs)
      ../examples
    ];
  };

  cargoLock.lockFile = ../Cargo.lock;

  env = {
    MANIFOLD3D_LIB_DIR = "${lib.getLib manifold}/lib";
    MANIFOLD3D_LIB_KIND = "static";
  };

  preBuild = ''
    if ! grep -rqF 'MANIFOLD_VERSION: &str = "v${manifold.version}";' \
      "$NIX_BUILD_TOP"/cargo-vendor-dir/manifold3d-sys-*/build.rs; then
      echo "nix/package.nix has Manifold ${manifold.version}, but manifold3d-sys wants another one" >&2
      exit 1
    fi
  '';

  cargoBuildFlags = [
    "--package"
    "fusio"
  ];

  # The tests compare with documents and schemas that are not in the source. CI runs them.
  doCheck = false;

  doInstallCheck = true;
  installCheckPhase = ''
    runHook preInstallCheck
    $out/bin/fusio --version | grep -F "$version"
    $out/bin/fusio export examples/demo -o "$TMPDIR/export"
    runHook postInstallCheck
  '';

  postInstall = ''
    install -Dm644 LICENSE NOTICE -t $out/share/doc/fusio
  '';

  meta = {
    description = "Design mechanical keycaps in plain text: check, draw, model and render a keyset";
    homepage = "https://fusio.raz.wtf";
    license = with lib.licenses; [
      asl20
      mit
      ofl
    ];
    mainProgram = "fusio";
    platforms = lib.platforms.unix;
  };
}
