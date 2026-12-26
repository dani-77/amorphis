PREFIX ?= /usr/local
DESTDIR ?=
CARGO ?= cargo

.PHONY: all install
all:
	$(CARGO) build --locked --release --bins

install: all
	install -d "$(DESTDIR)$(PREFIX)/bin" "$(DESTDIR)$(PREFIX)/share/amorphis/examples"
	install -m755 target/release/amorphis "$(DESTDIR)$(PREFIX)/bin/amorphis"
	install -m755 target/release/amorphis-idle "$(DESTDIR)$(PREFIX)/bin/amorphis-idle"
	install -m644 examples/x11.toml "$(DESTDIR)$(PREFIX)/share/amorphis/examples/x11.toml"
	install -m644 examples/wayland.toml "$(DESTDIR)$(PREFIX)/share/amorphis/examples/wayland.toml"
	install -m644 examples/idle.toml "$(DESTDIR)$(PREFIX)/share/amorphis/examples/idle.toml"
