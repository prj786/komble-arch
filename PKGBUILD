# Maintainer: scubba
#
# Komble — the ewe desktop's app store — native on libewe since 0.29 (it was a
# Tauri + Svelte app until 0.28; docs/KOMBLE-LIBEWE.md). Installs the polkit
# policy and the privileged helper beside the binary.

pkgname=komble-arch
# The git TAG and the pacman pkgver are different strings and always
# will be: a tag may carry -beta, an Arch pkgver may not contain a
# hyphen. Of the legal spellings only 0.12.1beta sorts BELOW the
# eventual 0.12.1 under vercmp. The archive is addressed by the TAG and
# extracts to <repo>-<tag without the leading v>, so the source URL and
# the directory below follow _tag, never pkgver. The release workflow
# rewrites both.
_tag=v0.29.0-beta
pkgver=0.29.0beta
pkgrel=1
pkgdesc="App store for Arch — pacman, the AUR and AppImages"
arch=('x86_64' 'aarch64')
url="https://github.com/prj786/komble-arch"
license=('MIT')

depends=(
  'wayland'                   # libewe opens libwayland-client (dlopen)
  'libxkbcommon'              # … and libxkbcommon, for the keyboard
  'polkit'                    # pkexec + the helper policy
  'pacman'
  'pacman-contrib'            # checkupdates: the Updates page's repo list
  'fakeroot'                  # … which checkupdates runs pacman -Sy under; base-devel
                              # brought it until ewe 0.44, a plain install has none
)
optdepends=(
  'expac: much faster package index — without it descriptions are unavailable'
  'base-devel: required to build AUR packages'
  'git: required to build AUR packages'
  'fuse2: needed to LAUNCH AppImages (integration works without it)'
  'vulkan-icd-loader: ICED_BACKEND=wgpu (the default is the tiny-skia software renderer)'
)
makedepends=('rust' 'cargo' 'git')   # git: libewe is a git dependency

# Arch turns LTO on by default in makepkg.conf, which injects -flto into CFLAGS
# and LDFLAGS. The `ring` crate (via reqwest/rustls) builds hand-written x86-64
# assembly, and that does not survive -flto: its objects become bitcode and the
# link then fails with a wall of
#   ld.lld: error: undefined symbol: ring_core_0_17_14__p256_mul_mont
# which reads like a missing dependency rather than a flags problem.
#
# Rust-level LTO is still on via [profile.release] in Cargo.toml, so this only
# disables makepkg's *C* LTO — no loss in the resulting binary.
options=(!lto !debug)

source=("$pkgname-$pkgver.tar.gz::$url/archive/refs/tags/$_tag.tar.gz")
sha256sums=('SKIP')

build() {
  cd "$srcdir/$pkgname-${_tag#v}"
  # one cargo workspace (crates/komble-core, app): one target/
  cargo build --release --locked -p komble
}

package() {
  cd "$srcdir/$pkgname-${_tag#v}"

  install -Dm755 target/release/komble "$pkgdir/usr/bin/komble"

  # The privileged helper. 0755 and root-owned: polkit authorises this exact
  # path, so it must not be writable by anyone who could then run it as root.
  install -Dm755 packaging/komble-helper "$pkgdir/usr/lib/komble/komble-helper"
  install -Dm644 packaging/io.github.komble.arch.policy \
    "$pkgdir/usr/share/polkit-1/actions/io.github.komble.arch.policy"

  install -Dm644 packaging/komble.desktop "$pkgdir/usr/share/applications/komble.desktop"
  for s in 32 64 128 256; do
    install -Dm644 "packaging/icons/${s}x${s}.png" \
      "$pkgdir/usr/share/icons/hicolor/${s}x${s}/apps/komble.png"
  done
  install -Dm644 packaging/komble.svg \
    "$pkgdir/usr/share/icons/hicolor/scalable/apps/komble.svg"

  install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
  # the faces libewe compiles into the binary: Geist is OFL, Lucide ISC
  install -Dm644 packaging/licenses/GEIST-LICENSE "$pkgdir/usr/share/licenses/$pkgname/GEIST-LICENSE"
  install -Dm644 packaging/licenses/LUCIDE-LICENSE "$pkgdir/usr/share/licenses/$pkgname/LUCIDE-LICENSE"
}
