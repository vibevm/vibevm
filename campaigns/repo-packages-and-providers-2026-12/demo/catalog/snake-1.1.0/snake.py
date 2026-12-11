#!/usr/bin/env python3
"""Terminal Snake: steer @ through the orchard and eat the * apples."""
import argparse
import os
import random
import sys
import time

VERSION = '1.1.0'
TITLE = 'Terminal Snake ' + VERSION + ' [Golden Edition]'
WIDTH, HEIGHT = 32, 14
DIRECTIONS = {'w': (0, -1), 'a': (-1, 0), 's': (0, 1), 'd': (1, 0)}


class Game:
    def __init__(self, rng):
        self.rng = rng
        self.high_score = 0
        self.restart()

    def restart(self):
        self.body = [(5, 6), (4, 6), (3, 6)]  # head first
        self.direction = DIRECTIONS['d']
        self.score = 0
        self.apples = 0
        self.finished = ''
        self.spawn()

    def spawn(self):
        occupied = set(self.body)
        free = [(x, y) for y in range(HEIGHT) for x in range(WIDTH)
                if (x, y) not in occupied]
        self.golden = self.apples % 4 == 3  # Every fourth apple is worth five points.
        self.food = self.rng.choice(free) if free else None
        if not free:
            self.finished = 'Orchard cleared!'

    def step(self, key=None):
        if self.finished:
            return
        dx, dy = self.direction
        turn = DIRECTIONS.get(key, self.direction)
        if turn != (-dx, -dy):
            self.direction = turn
        x = self.body[0][0] + self.direction[0]
        y = self.body[0][1] + self.direction[1]
        eating = (x, y) == self.food
        # When not growing, the old tail leaves its square on this tick.
        if (not 0 <= x < WIDTH or not 0 <= y < HEIGHT or
                (x, y) in (self.body if eating else self.body[:-1])):
            self.finished = 'Game over'
            return
        self.body.insert(0, (x, y))
        if eating:
            self.score += 5 if self.golden else 1
            self.apples += 1
            self.high_score = max(self.high_score, self.score)
            self.spawn()
        else:
            self.body.pop()

    def frame(self, paused):
        cells = [[' '] * WIDTH for _ in range(HEIGHT)]
        if self.food:
            x, y = self.food
            cells[y][x] = '$' if self.golden else '*'
        for x, y in self.body:
            cells[y][x] = 'o'
        x, y = self.body[0]
        cells[y][x] = '@'
        border = '+' + '-' * WIDTH + '+'
        return [TITLE, f'Score: {self.score}   Session best: {self.high_score}', border,
                *('|' + ''.join(row) + '|' for row in cells), border,
                self.finished or ('Paused' if paused else '* apple: 1   $ golden apple: 5'),
                'Arrows/WASD  P pause  R retry  Q quit']


def play(draw, read_key):
    game = Game(random.Random())
    paused, turn = False, None
    tick = time.monotonic() + 0.25
    draw(game.frame(paused))
    while True:
        key = read_key()
        now = time.monotonic()
        if key == 'q':
            return
        if key == 'p' and not game.finished:
            paused = not paused
            tick = now + 0.25
        elif key == 'r' and game.finished:
            game.restart()
            paused, turn, tick = False, None, now + 0.25
        elif key in DIRECTIONS and not paused:
            turn = key
        if not game.finished and not paused and now >= tick:
            game.step(turn)
            turn = None
            tick = now + max(0.075, 0.25 - game.score * 0.01)
            draw(game.frame(paused))
        elif key is not None:
            draw(game.frame(paused))
        time.sleep(0.012)


def curses_play(screen):
    import curses
    screen.keypad(True)
    screen.nodelay(True)
    try:
        curses.curs_set(0)
    except curses.error:
        pass
    arrows = {curses.KEY_UP: 'w', curses.KEY_LEFT: 'a',
              curses.KEY_DOWN: 's', curses.KEY_RIGHT: 'd'}

    def draw(lines):
        rows, cols = screen.getmaxyx()
        screen.erase()
        for y, line in enumerate(lines[:rows]):
            if cols > 1:
                screen.addnstr(y, 0, line, cols - 1)
        screen.refresh()

    def key():
        code = screen.getch()
        return chr(code).lower() if 0 <= code < 128 else arrows.get(code)

    play(draw, key)


def windows_play():
    import ctypes
    import msvcrt
    from ctypes import wintypes
    console = ctypes.windll.kernel32
    handle = wintypes.HANDLE(msvcrt.get_osfhandle(sys.stdout.fileno()))
    old = wintypes.DWORD()
    if not console.GetConsoleMode(handle, ctypes.byref(old)) or not console.SetConsoleMode(handle, old.value | 4):
        raise OSError('This game needs a console with ANSI support.')

    def key():
        if msvcrt.kbhit():
            char = msvcrt.getwch()
            if char in ('\x00', '\xe0'):
                return {'H': 'w', 'K': 'a', 'P': 's', 'M': 'd'}.get(msvcrt.getwch())
            return char.lower()
        return None

    def draw(lines):
        sys.stdout.write('\x1b[H' + '\n'.join(line + '\x1b[K' for line in lines))
        sys.stdout.flush()

    try:
        sys.stdout.write('\x1b[2J\x1b[?25l')
        play(draw, key)
    finally:
        sys.stdout.write('\x1b[?25h\n')
        sys.stdout.flush()
        console.SetConsoleMode(handle, old.value)


def self_test():
    game = Game(random.Random(1001))
    assert game.food not in game.body and len(game.body) == 3
    game.food = (7, 6)
    game.step('a')  # Cannot reverse into the neck.
    assert game.body[0] == (6, 6) and len(game.body) == 3
    game.step()
    assert game.body[0] == (7, 6) and len(game.body) == 4 and game.score == 1
    for x in (8, 9, 10):
        assert game.golden == (x == 10)
        game.food = (x, 6)
        game.step()
    assert len(game.body) == 7 and game.high_score == game.score == 8
    game.food = (0, 0)
    for _ in range(WIDTH):
        game.step()
    assert game.finished == 'Game over' and game.body[0] == (WIDTH - 1, 6)
    score = game.score
    game.restart()
    assert game.high_score == 8 and game.score == 0
    game.body = [(2, 1), (2, 2), (1, 2), (1, 1), (0, 1)]
    game.direction = DIRECTIONS['w']
    game.food = (0, 0)
    game.step('a')
    assert game.finished == 'Game over' and game.score == 0
    print(f'SNAKE_SELF_TEST_OK version={VERSION} score={score}')


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--version', action='version', version=TITLE)
    parser.add_argument('--self-test', action='store_true')
    if parser.parse_args().self_test:
        self_test()
        return
    if not (sys.stdin.isatty() and sys.stdout.isatty()):
        parser.exit(2, 'Interactive play needs a terminal; use --self-test for headless play.\n')
    try:
        import curses
    except ImportError:
        if os.name != 'nt':
            parser.exit(2, 'Interactive play needs Python curses support.\n')
        windows_play()
    else:
        curses.wrapper(curses_play)


if __name__ == '__main__':
    try:
        main()
    except KeyboardInterrupt:
        pass
