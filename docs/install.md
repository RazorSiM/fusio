# Install

## Download

| System | `fusio`, for the terminal | [Fusio Studio](studio.md), a window |
| --- | --- | --- |
| Linux, Intel and AMD | [fusio-linux-x86_64.tar.gz](https://github.com/RazorSiM/fusio/releases/latest/download/fusio-linux-x86_64.tar.gz) | [fusio-studio-linux-x86_64.tar.gz](https://github.com/RazorSiM/fusio/releases/latest/download/fusio-studio-linux-x86_64.tar.gz) |
| Linux, ARM | [fusio-linux-arm64.tar.gz](https://github.com/RazorSiM/fusio/releases/latest/download/fusio-linux-arm64.tar.gz) | [fusio-studio-linux-arm64.tar.gz](https://github.com/RazorSiM/fusio/releases/latest/download/fusio-studio-linux-arm64.tar.gz) |
| Windows | [fusio-windows-x86_64.zip](https://github.com/RazorSiM/fusio/releases/latest/download/fusio-windows-x86_64.zip) | [fusio-studio-windows-x86_64.zip](https://github.com/RazorSiM/fusio/releases/latest/download/fusio-studio-windows-x86_64.zip) |
| macOS, Apple silicon | [fusio-macos-arm64.tar.gz](https://github.com/RazorSiM/fusio/releases/latest/download/fusio-macos-arm64.tar.gz) | [fusio-studio-macos-arm64.tar.gz](https://github.com/RazorSiM/fusio/releases/latest/download/fusio-studio-macos-arm64.tar.gz) |

Either works without the other. Each is one file and needs nothing else. Releases up to 0.8 have
neither Fusio Studio nor anything for macOS.

Unpack Fusio Studio and start `fusio-studio`. For the terminal, copy `fusio` to a folder on your
`PATH`. On Linux that is

```sh
curl -L https://github.com/RazorSiM/fusio/releases/latest/download/fusio-linux-x86_64.tar.gz | tar -xz
install -D fusio-linux-x86_64/fusio ~/.local/bin/fusio
```

and on macOS

```sh
curl -L https://github.com/RazorSiM/fusio/releases/latest/download/fusio-macos-arm64.tar.gz | tar -xz
sudo mkdir -p /usr/local/bin
sudo cp fusio-macos-arm64/fusio /usr/local/bin/
```

Both run on Linux with glibc 2.28 or newer, which is every large distribution since 2019. NixOS and
Alpine are different: use [Nix](#nix-nixos-and-devenv) there, or [build it](#build-it).

On a Mac, both need macOS 14 or newer. There is no download for Macs with an Intel processor:
[build it](#build-it) there.

The programs are not signed, so Windows asks once whether to run them. macOS refuses those that a
browser has fetched until you allow them in System Settings, under Privacy & Security. It does not
mind those that `curl` has fetched, as above.

[All releases](https://github.com/RazorSiM/fusio/releases) have a list of their changes, and `SHA256SUMS` to check a download.
For those after 0.1.0, `gh attestation verify <file> -R RazorSiM/fusio` proves that a file was built
from this repository.

## Nix, NixOS and devenv

The repository is a flake for Linux, and for macOS on Apple silicon. To try Fusio without installing
it:

```sh
nix run github:RazorSiM/fusio -- info
```

`github:RazorSiM/fusio` is the newest state. For a release, put its tag behind it, such as
`github:RazorSiM/fusio/v0.1.0`. Nix builds the program, which takes a few minutes the first time.

For your user:

```sh
nix profile add github:RazorSiM/fusio
```

In a [devenv](https://devenv.sh), add the input to `devenv.yaml`

```yaml
inputs:
  fusio:
    url: github:RazorSiM/fusio
```

and the package to `devenv.nix`:

```nix
{ pkgs, inputs, ... }:

{
  packages = [ inputs.fusio.packages.${pkgs.stdenv.hostPlatform.system}.default ];
}
```

For NixOS, home-manager and nix-darwin, add the same input to your flake. Then use that package, or
the overlay, which makes it `pkgs.fusio`:

```nix
{
  nixpkgs.overlays = [ inputs.fusio.overlays.default ];
  environment.systemPackages = [ pkgs.fusio ];
}
```

## Build it

You need [Rust](https://rustup.rs) 1.89 or newer, CMake, a C++ compiler and git. It takes a few
minutes the first time.

```sh
git clone https://github.com/RazorSiM/fusio
cd fusio
cargo build --release
export PATH="$PWD/target/release:$PATH"
```

The last line is for the terminal that you are in. With [devenv](https://devenv.sh), which brings
all the tools, put `devenv shell --` before `cargo`.

## The C++ library

The meshes of caps with several parts are joined by [Manifold](https://github.com/elalish/manifold),
a C++ library that is linked statically. The build script of its Rust bindings fetches the C++ source
of a fixed release with git and compiles it, so the first build needs a network connection. To build
without one, set `MANIFOLD3D_LIB_DIR` to a folder that has the library already.

## Optional programs

| Program | For |
| --- | --- |
| [Blender](https://www.blender.org/download/) 5.3 or newer | [renders](pictures.md#renders) |
| [OctaneRender](https://home.otoy.com/render/octane-render/) for Blender | [renders with Octane](pictures.md#octanerender) instead of Blender's own Cycles |
| `avifenc` from [libavif](https://github.com/AOMediaCodec/libavif) | [AVIF files](pictures.md#for-the-web). The devenv has it |
| [curl](https://curl.se) | [keyboards from QMK](layouts.md#importing-from-qmk). Windows, macOS and most Linux systems have it |

Fusio finds them on the `PATH`. Everything else works without them. On a Mac, Blender is not on it by
itself. For the terminal, add its folder, `/Applications/Blender.app/Contents/MacOS`, and in Fusio
Studio, name `/Applications/Blender.app/Contents/MacOS/Blender` in the settings.

What curl fetches is QMK's repository as one file of about 15 MB, `qmk_firmware.tar.gz`. Fusio keeps
it in its cache folder and reads it from there the next time. `fusio import qmk` and `fusio coverage
--qmk` fetch a newer one with `--refresh`. You can delete it at any time.

| System | Cache folder |
| --- | --- |
| Linux | `$XDG_CACHE_HOME/fusio`, or `~/.cache/fusio` |
| macOS | `~/Library/Caches/fusio` |
| Windows | `%LOCALAPPDATA%\fusio` |

## A skill for AI agents

An agent that can run programs can work with Fusio: tell it to begin with `fusio guide`. With the
skill in `skills/fusio/` it does so by itself, when you ask for keycaps or it sees a keyset. The
installer of [skills.sh](https://skills.sh) puts it in place for Claude Code, Codex, Cursor and
others:

```sh
npx skills add RazorSiM/fusio
```

Without that, copy the folder to where your agent looks for skills, such as `~/.claude/skills/`. The
skill only points to the guide in the program, so it stays right when you update Fusio.

## Does it work?

```sh
fusio info
fusio list examples
```

Go on with [Your first keyset](getting-started.md).
