#!/usr/bin/env python3
"""Plays the finished program in a pseudo terminal and checks what a person
would notice: a duel by two players, with and without a keyboard that tells of
releases, the pause, handing over, small windows, and how it leaves the
terminal. Silent; the parts run side by side, under a minute.

usage: python3 asciiverse/play-check.py target/release/en-prise   (needs pyte)
"""
import fcntl, os, pty, re, select, struct, sys, tempfile, termios, time
from concurrent.futures import ThreadPoolExecutor

import pyte

program = os.path.abspath(sys.argv[1])
UP, DOWN, RIGHT, LEFT = "\x1b[A", "\x1b[B", "\x1b[C", "\x1b[D"


class Run:
    def __init__(self, args, size=(100, 30), kitty=False):
        self.kitty, self.out, self.code = kitty, bytearray(), None
        self.screen = pyte.Screen(*size)
        self.stream = pyte.ByteStream(self.screen)
        self.home = tempfile.TemporaryDirectory()
        self.log = os.path.join(self.home.name, "log")
        self.pid, self.fd = pty.fork()
        if self.pid == 0:
            log = os.open(self.log, os.O_WRONLY | os.O_CREAT)
            os.dup2(log, 2)
            env = {"HOME": self.home.name, "TERM": "xterm-256color", "COLORTERM": "truecolor", "PATH": os.environ["PATH"],
                   "RUST_LOG": "en_prise=debug", "LANG": "C.UTF-8"}
            os.execve(program, [program, "--mute", *args], env)
        fcntl.ioctl(self.fd, termios.TIOCSWINSZ, struct.pack("HHHH", size[1], size[0], 0, 0))
        self.read(1.2)

    def read(self, secs):
        end = time.time() + secs
        while (left := end - time.time()) > 0:
            if select.select([self.fd], [], [], left)[0]:
                try:
                    data = os.read(self.fd, 65536)
                except OSError:
                    return
                if not data:
                    return
                self.out += data
                self.stream.feed(re.sub(rb"\x1b\[[<>=?][0-9;]*u", b"", data))
                if b"\x1b[?u" in data and self.kitty:
                    os.write(self.fd, b"\x1b[?0u")
                if b"\x1b[c" in data:
                    os.write(self.fd, b"\x1b[?62c")

    def keys(self, *keys, wait=0.12):
        for k in keys:
            os.write(self.fd, k.encode())
            self.read(wait)

    def text(self):
        return "\n".join(self.screen.display)

    def logged(self):
        return open(self.log).read()

    def until(self, words, secs):
        end = time.time() + secs
        while words not in self.text() and time.time() < end:
            self.read(0.1)
        return words in self.text()

    def leave(self, key):
        os.write(self.fd, key.encode())
        end = time.time() + 3
        while time.time() < end:
            self.read(0.05)
            pid, status = os.waitpid(self.pid, os.WNOHANG)
            if pid:
                self.read(0.1)  # what it wrote last may still be on its way
                tail = bytes(self.out[-300:])
                return os.waitstatus_to_exitcode(status) == 0 and b"\x1b[?25h" in tail and b"\x1b[?1049l" in tail
        os.kill(self.pid, 9)
        os.waitpid(self.pid, 0)
        return False


def to_a_duel(run):
    """1. e4 d5 2. exd5"""
    skip = [" "]
    run.keys("\r", UP, UP, "\r", *skip, LEFT, UP, UP, UP, "\r", DOWN, DOWN, "\r", *skip, RIGHT, DOWN, "\r", LEFT, UP, "\r")
    return run.until("PAWN  FOR  D5", 3)


def plain_keyboard():
    run, res = Run(["--two", "--duel", "--seed", "4"]), []
    res.append(("the capture becomes a duel", to_a_duel(run)))
    run.read(1.2)
    res.append(("both names and the keys are shown", "WHITE PAWN" in run.text() and "BLACK PAWN" in run.text() and "WASD" in run.text()))
    run.keys("\x1b", wait=0.4)
    a = run.text()
    run.read(0.6)
    res.append(("Esc stops the clock", "Captures: you fight!" in a and a == run.text()))
    run.keys("\x1b", wait=0.3)
    # White walks up to the pawn and stabs; Black stands still
    run.keys("d", wait=0.05)
    end = time.time() + 25
    while "duel over" not in run.logged() and time.time() < end:
        run.keys(" ", wait=0.1)
    log = run.logged()
    res.append(("the one who fights beats the one who does not", "the pawn takes" in log))
    run.read(0.5)
    res.append(("the move is written down", "exd5" in run.text() and "✗" not in run.text()))
    run.keys("u", wait=0.3)
    res.append(("and can be taken back", "exd5" not in run.text()))
    res.append(("q leaves the terminal as it was", run.leave("q")))
    return res


def exact_keyboard():
    run, res = Run(["--two", "--duel", "--seed", "5"], kitty=True), []
    res.append(("the better keyboard is seen", "kitty_keyboard true" in run.logged()))
    res.append(("a duel begins", to_a_duel(run)))
    run.read(1.2)
    # Black: left arrow down, then up (CSI 1;1:3D)
    run.keys("\x1b[1;1:1D", wait=0.5)
    run.keys("\x1b[1;1:3D", wait=0.2)
    a = [row[:72] for row in run.screen.display[3:26]]
    colors = lambda: [(c.fg, c.bg) for y in range(6, 26) for c in (run.screen.buffer[y][x] for x in range(72))]
    before = colors()
    run.read(0.1)
    # nobody moves now: only the marks over the heads bob
    changed = sum(p != q for p, q in zip(before, colors()))
    res.append(("a key let go stops the walk", changed < 60 and bool(a)))
    run.keys("\t", wait=0.3)
    res.append(("Tab hands over", "take over again" in run.text()))
    end = time.time() + 45
    while "duel over" not in run.logged() and time.time() < end:
        run.read(0.3)
    res.append(("and the two settle it", "duel over" in run.logged()))
    res.append(("Ctrl-C leaves the terminal as it was", run.leave("\x1b[99;5u")))
    return res


def watching(size):
    run, res = Run(["--watch", "--duel", "--easy", "--seed", "9"], size), []
    end = time.time() + 40
    while "duel over" not in run.logged() and time.time() < end:
        run.read(0.3)
    run.read(1)
    res.append((f"the computer duels itself at {size[0]}x{size[1]}", "duel over" in run.logged()))
    for w, h in [(40, 12), (190, 50), size]:
        fcntl.ioctl(run.fd, termios.TIOCSWINSZ, struct.pack("HHHH", h, w, 0, 0))
        run.screen.resize(h, w)
        run.read(0.4)
    res.append((f"resizing does no harm ({size[0]}x{size[1]})", run.leave("q")))
    return res


with ThreadPoolExecutor(4) as pool:
    jobs = [pool.submit(plain_keyboard), pool.submit(exact_keyboard), pool.submit(watching, (100, 30)), pool.submit(watching, (60, 24))]
    results = [r for j in jobs for r in j.result()]
for name, good in results:
    print("ok  " if good else "FAIL", name)
sys.exit(not all(good for _, good in results))
