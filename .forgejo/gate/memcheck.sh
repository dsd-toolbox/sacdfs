#!/bin/bash
# valgrind memcheck of every test binary (scripts/leak-check.sh memcheck) with its positive control: the same
# valgrind options must find the definite leak of a small C program, in the same job, first.
# usage: memcheck.sh OUTDIR [ONLY [EXCEPT [SHARD]]]   (run in the source tree; ONLY and EXCEPT are the regexes of leak-check.sh, SHARD is K/N)
set -u
out=$1; mkdir -p "$out"
cat > "$out/leaker.c" <<'C'
#include <stdlib.h>
#include <string.h>
int main(void) { char *p = malloc(4096); memset(p, 1, 4096); p = 0; return 0; }
C
gcc -g -O0 -o "$out/leaker" "$out/leaker.c" || exit 1
valgrind --leak-check=full --show-leak-kinds=definite,indirect --errors-for-leak-kinds=definite,indirect --error-exitcode=9 "$out/leaker" > "$out/control.log" 2>&1
rc=$?
if [[ $rc != 9 ]] || ! grep -q "definitely lost: 4,096 bytes" "$out/control.log"; then echo "FAIL: the positive control did not fail as it must (exit $rc)"; tail -20 "$out/control.log"; exit 1; fi
echo "positive control: valgrind found the 4,096-byte leak (exit 9), as it must"
# Each test runs as its own process under valgrind with a limit (leak-check.sh): 2400 s by default, which a
# healthy test of the gate came within 18 % of (concurrent::readers_of_one_disc_on_several_threads took 1267 to
# 1970 s in the gates of 17 and 19 Dec and was killed at 2400 s on a loaded runner, run 19157). The limit is
# there for a hang, so it is sized at 2.4 times the longest measured test (4800 s); the longest shard of the
# gate takes 83 minutes against the job's 170.
export TEST_TIMEOUT=${TEST_TIMEOUT:-4800}
ONLY=${2:-.} EXCEPT=${3:-^\$} SHARD=${4:-} OUT=$PWD/target/leak-check setpriv --inh-caps=-all --ambient-caps=-all scripts/leak-check.sh memcheck 2>&1 | tee "$out/memcheck.log"
rc=${PIPESTATUS[0]}
cp -r target/leak-check "$out/logs" 2>/dev/null
exit "$rc"
