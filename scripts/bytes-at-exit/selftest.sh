#!/bin/sh
# SPDX-License-Identifier: GPL-3.0-or-later
# Self-test of the bytes-at-exit shim (scripts/bytes-at-exit/shim.c), and its positive control:
# a program that frees everything must report 0 live bytes, and the same program leaving 3 blocks of
# 1000 bytes at exit must report exactly 3000 in 3 blocks. A shim that cannot tell them apart
# fails here. Needs only gcc. Exit 0 on PASS, 1 on FAIL.
set -eu
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
gcc -O2 -Wall -Wextra -fPIC -shared -o "$work/libbytes-at-exit.so" "$here/shim.c" -ldl -lpthread
cat >"$work/t.c" <<'C'
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
int main(int argc, char **argv) {
    int leak = argc > 1 ? atoi(argv[1]) : 0;
    for (int i = 0; i < 1000; i++) {
        char *p = malloc(100 + i);
        memset(p, 1, 100 + i);
        p = realloc(p, 5000);
        free(p);
        void *q;
        if (posix_memalign(&q, 4096, 10000) || ((uintptr_t)q & 4095)) return 2;
        free(q);
        char *c = calloc(10, 10);
        for (int j = 0; j < 100; j++) if (c[j]) return 3;
        free(c);
    }
    static void *volatile sink; /* volatile: the leak must not be optimised away */
    for (int i = 0; i < leak; i++) sink = malloc(1000);
    return 0;
}
C
gcc -O1 -o "$work/t" "$work/t.c"
run() { rm -f "$work/out"; BYTES_AT_EXIT_FILE="$work/out" LD_PRELOAD="$work/libbytes-at-exit.so" "$work/t" "$1"; cat "$work/out"; }
clean=$(run 0)
leaky=$(run 3)
echo "clean: $clean"
echo "control (3 x 1000 bytes left at exit): $leaky"
case $clean in *" live_bytes=0 live_blocks=0 "*) ;; *) echo "FAIL: the clean run did not end at 0"; exit 1 ;; esac
case $leaky in *" live_bytes=3000 live_blocks=3 "*) ;; *) echo "FAIL: the control did not show exactly 3000 bytes in 3 blocks"; exit 1 ;; esac
echo "PASS: the shim counts exactly, and its control fails as intended"
