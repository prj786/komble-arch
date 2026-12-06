# Maintainer: scubba
#
# Tauri v2 has no pacman bundler, so this PKGBUILD — not `tauri build` — is how
# Komble is packaged for Arch. It also installs the polkit policy and the
# privileged helper, which on the Debian build were carried inside the .deb.

pkgname=komble-arch
# The git TAG and the pacman pkgver are different strings and always
# will be: a tag may carry -beta, an Arch pkgver may not contain a
# hyphen. Of the legal spellings only 0.12.1beta sorts BELOW the
# eventual 0.12.1 under vercmp. The archive is addressed by the TAG and
# extracts to <repo>-<tag without the leading v>, so the source URL and
# the directory below follow _tag, never pkgver. The release workflow
# rewrites both.
_tag=v0.28.0-beta
pkgver=0.28.0beta
pkgrel=1
pkgdesc="App store for Arch — pacman, the AUR and AppImages"
arch=('x86_64' 'aarch64')
url="https://github.com/prj786/komble-arch"
license=('MIT')

depends=(
  'webkit2gtk-4.1'
  'gtk3'
  'libayatana-appindicator'   # tray icon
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
)
makedepends=('rust' 'cargo' 'nodejs' 'npm')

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
sha256sums=('fd481aa3eba462a3f5d9c1cafaf5a03f5cd0f34a9760d15f1fc7a3c247b874d7')

build() {
  cd "$srcdir/$pkgname-${_tag#v}"
  npm ci
  # Build through the Tauri CLI, NOT bare `cargo build`.
  #
  # tauri-build decides at compile time whether this is a dev or a production
  # build. A plain `cargo build --release` leaves it in dev mode, so
  # generate_context!() bakes in devUrl (http://localhost:5173) instead of the
  # bundled frontend — the app then starts and shows
  # "Could not connect to localhost: Connection refused" because it is waiting
  # for a vite dev server that does not exist on a user's machine.
  #
  # --no-bundle: the PKGBUILD does the packaging, so skip AppImage/deb output.
  npm run tauri build -- --no-bundle
}

package() {
  cd "$srcdir/$pkgname-${_tag#v}"

  install -Dm755 src-tauri/target/release/komble-arch "$pkgdir/usr/bin/komble"

  # The privileged helper. 0755 and root-owned: polkit authorises this exact
  # path, so it must not be writable by anyone who could then run it as root.
  install -Dm755 packaging/komble-helper "$pkgdir/usr/lib/komble/komble-helper"
  install -Dm644 packaging/io.github.komble.arch.policy \
    "$pkgdir/usr/share/polkit-1/actions/io.github.komble.arch.policy"

  install -Dm644 packaging/komble.desktop "$pkgdir/usr/share/applications/komble.desktop"
  for s in 32 64 128 256; do
    install -Dm644 "src-tauri/icons/${s}x${s}.png" \
      "$pkgdir/usr/share/icons/hicolor/${s}x${s}/apps/komble.png"
  done
  install -Dm644 packaging/komble.svg \
    "$pkgdir/usr/share/icons/hicolor/scalable/apps/komble.svg"
  install -Dm644 LICENSE "$pkgdir/usr/share/licenses/$pkgname/LICENSE"
}
