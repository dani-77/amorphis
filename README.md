<p align="center"><img src="assets/amorphis-logo.png" width="96" alt="Amorphis logo"></p>

<h1 align="center">Amorphis</h1>

<p align="center">A small, fail-closed screen locker for Wayland and X11.</p>

---

Amorphis is a security-first screen locker in the spirit of `slock`: one small
program, PAM authentication, real locking mechanisms for both display systems,
and optional blurred or pixelated backgrounds without turning the lock screen
into a desktop shell.

Amorphis is still early-stage software. The Wayland backend has been
smoke-tested on Wasp, Spitfire, Hyprland, and SomeWM and the X11 backend on
Xorg, but the full physical multi-monitor, repeated suspend/resume, and
extended hostile-input test matrix is not complete. Do not yet rely on Amorphis
as the sole protection for an important session.

## Features

- **Real Wayland locking** — uses `ext-session-lock-v1`; it never substitutes a
  fullscreen, layer-shell, or XWayland window for a session lock.
- **Real X11 backend** — creates opaque override-redirect windows and verifies
  both keyboard and pointer grabs, with RandR resize handling.
- **PAM authentication** — shares one fail-closed authentication path across
  both backends and never places passwords in logs, arguments, or files.
- **Password memory hygiene** — uses a fixed-capacity buffer, explicit erasure,
  disabled process dumps, and best-effort `mlock` with a visible warning when
  the operating-system limit prevents swap protection.
- **Length-independent feedback** — a central ring pulses teal for input,
  cycles three fixed dots while PAM is working, and turns red briefly after a
  failed attempt without displaying the password length.
- **Safe background fallback** — custom PNG → embedded branded image → opaque
  solid colour. A broken or oversized image never prevents the session locking.
- **Blur and pixelation** — `blur`, `pixelate`, or both, processed in a bounded
  worker after the first opaque frame is established.
- **Per-output desktop capture** — X11 root capture and native Wayland capture
  through `ext-image-copy-capture-v1`, with no portal prompt or screenshot
  daemon.
- **Predictable image fitting** — `cover`, `contain`, and `center`, with explicit
  image dimension and memory limits.

## Installing

<details>
<summary><b>Void Linux</b></summary>

Install the build dependencies:

```sh
sudo xbps-install -S rust cargo pkg-config pam-devel \
  libxkbcommon-devel libxcb-devel wayland-devel
```

Build and install Amorphis and its PAM policy:

```sh
git clone https://github.com/dani-77/amorphis.git
cd amorphis
make
sudo make install
sudo install -o root -g root -m0644 \
  contrib/pam/amorphis.void /etc/pam.d/amorphis
```
</details>

<details>
<summary><b>FreeBSD</b></summary>

Experimental, tried on FreeBSD 14.5. As root:

```sh
pkg install rust pkgconf libxkbcommon libxcb wayland unix-selfauth-helper
make install
install -o root -g wheel -m 0644 \
  contrib/pam/amorphis.freebsd /usr/local/etc/pam.d/amorphis
```

Do not leave out `unix-selfauth-helper`: without it no password can unlock the
screen. `amorphis-idle` needs `XDG_RUNTIME_DIR`, and its `[suspend]` table does
nothing because there is no logind.
</details>

<details>
<summary><b>Build from source (other distributions)</b></summary>

Amorphis needs a Rust toolchain plus development headers for PAM, XKB Common,
XCB, and Wayland. Package names vary by distribution.

```sh
git clone https://github.com/dani-77/amorphis.git
cd amorphis
cargo build --release
sudo make install PREFIX=/usr/local
```

Before running it, install a distribution-appropriate PAM policy named
`amorphis`. Starting points and the associated lockout warning are in
[`contrib/pam/README.md`](contrib/pam/README.md).
</details>

## Using it

For setup, accepted TOML keys, and complete examples, see the
[configuration guide](CONFIGURATION.md).

`amorphis-idle` can defer idle rules while selected MPRIS players are playing,
when applications request inhibition over the session bus, or for a set time
with `amorphis-idle inhibit --for SECONDS`.

Running `amorphis` without arguments detects X11 or Wayland and reads
`x11.toml` or `wayland.toml` from `${XDG_CONFIG_HOME:-$HOME/.config}/amorphis/`.
If the profile is absent, the normal embedded background is used. An invalid
profile stops before locking and reports its path and error. Profiles are read
again on each invocation. `WAYLAND_DISPLAY` takes priority over `DISPLAY`, so
XWayland does not select the X11 backend. The existing `--backend` commands
below still work and use only the supplied CLI options.

On Linux, Amorphis refuses to lock when `NoNewPrivs` is active. PAM policies
using `pam_unix` may need a privileged password helper, which cannot work under
that restriction. Launch the locker from the normal user session, outside a
sandbox that sets `NoNewPrivs`.

Example profiles are installed under `/usr/local/share/amorphis/examples/`
with the default `PREFIX`; copy and edit them in your config directory.

`amorphis-idle` reads `idle.toml` from the same config directory and runs as
the current user. Each `[[rule]]` needs a positive `timeout` in seconds and a
`command`, `command_x11`, or `command_wayland` applicable to the active session.
A session-specific command takes priority over `command`. Optional
`resume_command` runs after activity returns if the idle command fired. Commands
are passed to `sh -c`. Activity may return while the locker is still open, so
`resume_command` is not a post-unlock hook. For example:

```toml
[[rule]]
timeout = 300
command = "amorphis"
```

An optional `[suspend]` table runs a command before the machine suspends, on
both X11 and Wayland, and takes the same three command keys. It needs logind
or elogind. The daemon holds the suspend back until the command exits, or for
two seconds if it keeps running, as lockers do:

```toml
[suspend]
command = "amorphis"
```

Start `amorphis-idle` once in your session startup. Wayland requires the
compositor's `ext-idle-notify-v1` protocol; X11 requires MIT-SCREEN-SAVER.
Missing protocols are reported as errors. Idle detection runs independently of
the locker process.

Both backends use the embedded branded background by default:

```sh
amorphis --backend wayland
amorphis --backend x11
```

Use a custom PNG and choose how it fits the output (the examples use Wayland;
replace it with `x11` to use the X11 backend):

```sh
amorphis --backend wayland --image /path/to/background.png --fit cover
```

Apply blur, pixelation, or both:

```sh
amorphis --backend wayland --image /path/to/background.png \
  --effect blur-pixelate --blur-radius 16 --pixel-size 16
```

Capture the current desktop before covering it and apply the same effects in
memory:

```sh
amorphis --backend wayland --capture \
  --effect blur-pixelate --blur-radius 16 --pixel-size 16
```

Replace `wayland` with `x11` to use X11 root capture. On Wayland, `--capture`
requires both `ext-output-image-capture-source-v1` and
`ext-image-copy-capture-v1`. If capture is unavailable, refused, times out, or
offers no supported SHM format, Amorphis uses the embedded image and finally
the solid colour without cancelling the lock.

The effects also work with the embedded image when `--image` is omitted. Use
the final solid-colour fallback explicitly with:

```sh
amorphis --backend wayland --solid
amorphis --backend x11 --solid
```

Type the account password and press `Enter` to unlock. Input is deliberately
hidden; `Backspace` removes one character, `Ctrl+U` or `Escape` clears the
current entry, and a failed authentication attempt leaves the session locked.

Amorphis always covers every output/root advertised by the display server. It
does not offer selective per-monitor locking; newly connected outputs receive
an opaque solid frame even when no pre-lock capture exists for them.

## Current status

The no-argument session selection and `amorphis-idle` have been validated in
real sessions: Wasp, Spitfire, Whiplash, and Niri on Wayland, plus PWM on Xorg.
Each session completed two 60-second idle, lock, unlock, and resume cycles.
PWM selected `command_x11` and launched `slock`; the Wayland sessions selected
`command_wayland` even where `DISPLAY` was present. A failed password attempt
on Wasp kept the session locked until a correct attempt. These tests used
temporary user configuration and stopped the daemon after the second cycle.

The Wayland path has been tested on Wasp 0.9.1 / wlroots 0.20.2 with PAM, the
embedded fallback, a 7680×4320 custom PNG, native desktop capture, and combined
blur/pixelation. The X11 path has been tested in a real Xorg session with
keyboard and pointer capture, PAM unlock, the embedded fallback, blur, and
pixelation, including desktop capture with the combined effect. The wider
security matrix still requires live testing. X11 desktop capture has also been
smoke-tested under Xephyr. Wayland per-output capture has been smoke-tested on
a nested Wasp instance with two virtual outputs and distinct content on each.
A physical two-output Wasp session subsequently confirmed simultaneous
pixelated coverage; disconnecting and reconnecting HDMI while locked kept the
internal display covered and gave the returning output an immediate opaque
solid frame, as designed.
A real Wayland suspend/resume cycle was also completed while capture with
combined blur/pixelation was active: the lock remained covered after resume,
rejected two failed authentication attempts, and unlocked normally only after
successful PAM authentication.
The authentication indicator has automated renderer/state coverage and has
been smoke-tested with injected input and a rejected PAM attempt under Xephyr;
input, animated verification, timed failure feedback, and successful unlock
have also been confirmed visually in a real Wayland session.
A physical Spitfire 0.5.3 login session (Smithay) separately confirmed protocol
discovery, native output capture, pixelation, session-lock coverage, rejected
PAM feedback, and successful PAM unlock. A prior nested test reached the same
capture and unlock path.
A physical Hyprland 0.56.2 session, running with system Aquamarine 0.15.1,
confirmed all three required protocols, native output capture with pixelation,
rejected PAM feedback, continued lock coverage, and successful PAM unlock.
A headless SomeWM 2.1.0 regression test confirmed stable lock-surface keyboard
focus and injected key delivery after aligning Wayland initialization with
swaylock's lock-request ordering. A physical SomeWM session then confirmed the
embedded fallback with pixelation, rejected PAM feedback, and successful PAM
unlock.
The command-line parser, PNG decoder, and bounded image operations have also
completed local and GitHub-hosted libFuzzer runs under AddressSanitizer without
a crash. CI now checks formatting, all 51 unit tests, Clippy, release builds,
fuzz-harness compilation, advisories, dependency bans, licenses, and sources.
The finalized Void template has produced and installed a valid
`amorphis-0.1.0_1` XBPS package from the public signed tag in a clean
`void-packages` tree.

See [SECURITY.md](SECURITY.md) before relying on either backend. X11 cannot
retain a lock if the process or X server is killed; Wayland support depends on
the compositor advertising `ext-session-lock-v1`.

## Development

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
cargo audit
cargo deny check
cargo deny --manifest-path fuzz/Cargo.toml --config fuzz/deny.toml check
```

The `fuzz/` workspace contains bounded libFuzzer targets for command-line
parsing, PNG decoding, and image effects/fitting. With `cargo-fuzz` and a
nightly Rust toolchain installed, run for example:

```sh
cargo fuzz run cli -- -max_len=4096
cargo fuzz run png_decode -- -max_len=1048576
cargo fuzz run image_ops -- -max_len=4096
```

GitHub Actions repeats a bounded run of all three targets every Sunday and can
also be started manually from the `Fuzz` workflow.

With Xephyr and ImageMagick installed, the disposable two-screen X11 smoke test
also checks per-root capture and RandR resizing without locking the host display:

```sh
contrib/tests/x11-multiscreen-smoke.sh
```

The design, security boundaries, implementation plan, and remaining acceptance
tests are documented in:

- [`AMORPHIS_DIRECAO.md`](AMORPHIS_DIRECAO.md)
- [`AMORPHIS_PROPOSTA_TECNICA.md`](AMORPHIS_PROPOSTA_TECNICA.md)
- [`CHANGELOG.md`](CHANGELOG.md)
- [`RELEASING.md`](RELEASING.md)

## License

MIT — see [LICENSE](LICENSE).
