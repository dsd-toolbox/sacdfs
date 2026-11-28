// SPDX-License-Identifier: GPL-3.0-or-later
/*
 * A counting allocator shim for the bytes-at-exit check (the memory-testing standard): LD_PRELOAD it
 * into the released, unmodified, dynamically linked sacdfs. It counts every byte the process has
 * allocated and not freed, exactly (each block has a 16-byte header holding its size, so no free
 * event can be missed the way an external recorder's can), and at exit prints one line to stderr:
 *
 *     bytes-at-exit pid=<pid> live_bytes=<n> live_blocks=<n> peak_bytes=<n> allocs=<n>
 *
 * It wraps malloc, calloc, realloc, reallocarray, free, posix_memalign, aligned_alloc, memalign
 * and valloc/pvalloc; it does not wrap anything else (a library that maps memory by itself is not
 * counted). Blocks the dynamic loader allocated before the shim was bound are freed by the
 * original free: they carry no header, which free() recognises by the address (see `ours`).
 * Counting is atomic and lock-free, so threads are fine.
 *
 *   gcc -O2 -fPIC -shared -o libbytes-at-exit.so shim.c -ldl -lpthread
 *   LD_PRELOAD=$PWD/libbytes-at-exit.so sacdfs ...
 *
 * BYTES_AT_EXIT_FILE=<path> appends the line to that file instead of stderr.
 * A child process that is exec'ed keeps the preload and prints its own line (its pid differs).
 */
#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <pthread.h>
#include <fcntl.h>
#include <stdlib.h>
#include <stdatomic.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

#define HDR 16
#define MAGIC 0x5348494d5f414c4cULL /* "SHIM_ALL" */

typedef struct {
    uint64_t magic;
    uint64_t size;
} hdr_t;

static void *(*real_malloc)(size_t);
static void (*real_free)(void *);
static void *(*real_realloc)(void *, size_t);

static _Atomic long long live_bytes, live_blocks, peak, allocs;

/* The loader may call malloc before our symbols are resolved: serve those from a small static
   arena (never freed, never counted, recognised by address). */
static char boot[1 << 16] __attribute__((aligned(16)));
static _Atomic size_t boot_used;

static int in_boot(const void *p) { return (const char *)p >= boot && (const char *)p < boot + sizeof boot; }

static void *boot_alloc(size_t n) {
    n = (n + 15) & ~(size_t)15;
    size_t at = atomic_fetch_add(&boot_used, n);
    if (at + n > sizeof boot) return NULL;
    return boot + at;
}

static void init(void) {
    if (real_malloc) return;
    real_free = dlsym(RTLD_NEXT, "free");
    real_realloc = dlsym(RTLD_NEXT, "realloc");
    real_malloc = dlsym(RTLD_NEXT, "malloc");
}

static int resolving;

static void note_alloc(size_t n) {
    long long now = atomic_fetch_add(&live_bytes, (long long)n) + (long long)n;
    atomic_fetch_add(&live_blocks, 1);
    atomic_fetch_add(&allocs, 1);
    long long p = atomic_load(&peak);
    while (now > p && !atomic_compare_exchange_weak(&peak, &p, now)) {}
}

static void note_free(size_t n) {
    atomic_fetch_sub(&live_bytes, (long long)n);
    atomic_fetch_sub(&live_blocks, 1);
}

/* Header for a block of `n` bytes at alignment `al` (a power of two, at least 16): the user
   pointer is `base + off` where off is a multiple of al that leaves room for the header just
   before it. The header's `size` is n; the base is stored just below the header. */
typedef struct {
    void *base;
    uint64_t magic;
    uint64_t size;
    uint64_t pad;
} full_t;

static void *make(size_t n, size_t al) {
    if (al < 16) al = 16;
    if (!real_malloc) {
        if (resolving) return boot_alloc(n + al + sizeof(full_t));
        resolving = 1;
        init();
        resolving = 0;
    }
    size_t total = n + al + sizeof(full_t);
    if (total < n) { errno = ENOMEM; return NULL; }
    char *base = real_malloc(total);
    if (!base) return NULL;
    uintptr_t u = ((uintptr_t)base + sizeof(full_t) + al - 1) & ~(uintptr_t)(al - 1);
    full_t *h = (full_t *)(u - sizeof(full_t));
    h->base = base;
    h->magic = MAGIC;
    h->size = n;
    note_alloc(n);
    return (void *)u;
}

static full_t *hdr_of(void *p) { return (full_t *)((uintptr_t)p - sizeof(full_t)); }

static int ours(void *p) { return !in_boot(p) && hdr_of(p)->magic == MAGIC; }

void *malloc(size_t n) { return make(n, 16); }

void *calloc(size_t a, size_t b) {
    size_t n;
    if (__builtin_mul_overflow(a, b, &n)) { errno = ENOMEM; return NULL; }
    void *p = make(n, 16);
    if (p) memset(p, 0, n);
    return p;
}

void free(void *p) {
    if (!p || in_boot(p)) return;
    if (!real_free) init();
    if (!ours(p)) { real_free(p); return; }
    full_t *h = hdr_of(p);
    size_t n = h->size;
    void *base = h->base;
    h->magic = 0;
    note_free(n);
    real_free(base);
}

void *realloc(void *p, size_t n) {
    if (!p) return make(n, 16);
    if (in_boot(p) || !ours(p)) {
        /* Not ours (loader-era): move it into a counted block. The old size is unknown; the old
           block is left alone (a few bytes of loader memory, never counted). */
        void *q = make(n, 16);
        if (q && !in_boot(p)) {
            /* copying n bytes could overread a block we cannot size: copy nothing beyond what
               malloc_usable_size reports */
            size_t have = ((size_t (*)(void *))dlsym(RTLD_NEXT, "malloc_usable_size"))(p);
            memcpy(q, p, have < n ? have : n);
            real_free(p);
        }
        return q;
    }
    if (n == 0) { free(p); return NULL; }
    size_t old = hdr_of(p)->size;
    void *q = make(n, 16);
    if (!q) return NULL;
    memcpy(q, p, old < n ? old : n);
    free(p);
    return q;
}

void *reallocarray(void *p, size_t a, size_t b) {
    size_t n;
    if (__builtin_mul_overflow(a, b, &n)) { errno = ENOMEM; return NULL; }
    return realloc(p, n);
}

int posix_memalign(void **out, size_t al, size_t n) {
    if (al < sizeof(void *) || (al & (al - 1))) return EINVAL;
    void *p = make(n, al);
    if (!p) return ENOMEM;
    *out = p;
    return 0;
}

void *aligned_alloc(size_t al, size_t n) {
    if (al == 0 || (al & (al - 1))) { errno = EINVAL; return NULL; }
    return make(n, al);
}

void *memalign(size_t al, size_t n) { return make(n, al); }
void *valloc(size_t n) { return make(n, (size_t)sysconf(_SC_PAGESIZE)); }
void *pvalloc(size_t n) {
    size_t pg = (size_t)sysconf(_SC_PAGESIZE);
    return make((n + pg - 1) & ~(pg - 1), pg);
}

/* BYTES_AT_EXIT_EVERY=<seconds>: a thread appends one line every that many seconds while the process runs:
 *     bytes-sample pid=<pid> t=<seconds since start> live_bytes=<n> live_blocks=<n> peak_bytes=<n> allocs=<n>
 * to BYTES_AT_EXIT_FILE (else stderr). Live bytes that stay flat while the resident size climbs is memory the
 * allocator keeps, not memory the program holds. The thread allocates nothing (it only formats into a buffer
 * on its own stack and writes), so it does not disturb the count. */
static void *sampler(void *arg) {
    long every = (long)(intptr_t)arg;
    time_t t0 = time(NULL);
    for (;;) {
        sleep((unsigned)every);
        char line[220];
        int k = snprintf(line, sizeof line,
                         "bytes-sample pid=%d t=%ld live_bytes=%lld live_blocks=%lld peak_bytes=%lld allocs=%lld\n",
                         (int)getpid(), (long)(time(NULL) - t0), atomic_load(&live_bytes), atomic_load(&live_blocks),
                         atomic_load(&peak), atomic_load(&allocs));
        if (k <= 0) continue;
        const char *path = getenv("BYTES_AT_EXIT_FILE");
        int fd = 2;
        if (path && *path) {
            fd = open(path, O_WRONLY | O_APPEND | O_CREAT, 0600);
            if (fd < 0) fd = 2;
        }
        ssize_t w = write(fd, line, (size_t)k);
        (void)w;
        if (fd != 2) close(fd);
    }
    return NULL;
}

__attribute__((constructor)) static void start_sampler(void) {
    const char *e = getenv("BYTES_AT_EXIT_EVERY");
    long every = e ? atol(e) : 0;
    if (every <= 0) return;
    pthread_t t;
    pthread_attr_t a;
    pthread_attr_init(&a);
    pthread_attr_setdetachstate(&a, PTHREAD_CREATE_DETACHED);
    pthread_attr_setstacksize(&a, 64 * 1024);
    if (pthread_create(&t, &a, sampler, (void *)(intptr_t)every) != 0) return;
}

__attribute__((destructor)) static void report(void) {
    char line[200];
    int k = snprintf(line, sizeof line,
                     "bytes-at-exit pid=%d live_bytes=%lld live_blocks=%lld peak_bytes=%lld allocs=%lld\n",
                     (int)getpid(), atomic_load(&live_bytes), atomic_load(&live_blocks), atomic_load(&peak),
                     atomic_load(&allocs));
    if (k <= 0) return;
    /* BYTES_AT_EXIT_FILE: append there instead. Some programs (GNU coreutils' ls and cat) close
       stderr in their own exit handler, which runs before this destructor. */
    const char *path = getenv("BYTES_AT_EXIT_FILE");
    int fd = 2;
    if (path && *path) {
        fd = open(path, O_WRONLY | O_APPEND | O_CREAT, 0600);
        if (fd < 0) fd = 2;
    }
    ssize_t w = write(fd, line, (size_t)k);
    (void)w;
    if (fd != 2) close(fd);
}
