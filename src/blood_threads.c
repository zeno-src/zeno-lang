
/* A call in which Blood may ask something of Zeno: run on a thread of its
   own, which waits while Zeno answers (THREADS in src/blood_write.rs). */
#if defined(_WIN32)
#include <windows.h>
typedef HANDLE zb_thread;
typedef CRITICAL_SECTION zb_lock;
typedef CONDITION_VARIABLE zb_bell;
#define zb_lock_new(l) InitializeCriticalSection(l)
#define zb_lock_end(l) DeleteCriticalSection(l)
#define zb_take_lock(l) EnterCriticalSection(l)
#define zb_give_lock(l) LeaveCriticalSection(l)
#define zb_bell_new(b) InitializeConditionVariable(b)
#define zb_bell_end(b) ((void) 0)
#define zb_ring(b) WakeAllConditionVariable(b)
#define zb_wait(b, l) SleepConditionVariableCS(b, l, INFINITE)
#define ZB_THREAD_OF_ITS_OWN DWORD WINAPI
#define ZB_ENDED 0
#else
#include <pthread.h>
typedef pthread_t zb_thread;
typedef pthread_mutex_t zb_lock;
typedef pthread_cond_t zb_bell;
#define zb_lock_new(l) pthread_mutex_init(l, NULL)
#define zb_lock_end(l) pthread_mutex_destroy(l)
#define zb_take_lock(l) pthread_mutex_lock(l)
#define zb_give_lock(l) pthread_mutex_unlock(l)
#define zb_bell_new(b) pthread_cond_init(b, NULL)
#define zb_bell_end(b) pthread_cond_destroy(b)
#define zb_ring(b) pthread_cond_broadcast(b)
#define zb_wait(b, l) pthread_cond_wait(b, l)
#define ZB_THREAD_OF_ITS_OWN void *
#define ZB_ENDED NULL
#endif
#if defined(_MSC_VER)
#define ZB_LOCAL __declspec(thread)
#else
#define ZB_LOCAL _Thread_local
#endif

typedef int64_t (*zb_call_of_blood)(const uint8_t *, size_t);
enum { ZB_BLOOD_RUNS, ZB_BLOOD_ASKS, ZB_BLOOD_ENDED };
typedef struct zb_call {
    struct zb_call *below;
    zb_call_of_blood run;
    zb_thread thread;
    zb_lock lock;
    zb_bell bell;
    int state;
    /* What goes across now, whichever way. */
    uint8_t *bytes;
    size_t size;
    int64_t result;
    char text[1024];
} zb_call;

static zb_call *zb_pile;
static ZB_LOCAL zb_call *zb_mine;
/* What the last call gave, or the last thing asked. */
static uint8_t *zb_bytes;
static size_t zb_size;

extern void ZI_hook(uint64_t ask, uint64_t fetch);
extern int32_t ZR_thread_enter(void);
extern void ZR_thread_leave(void);

static uint8_t *zb_copy(const uint8_t *p, size_t n) {
    uint8_t *copy = malloc(n ? n : 1);
    if (!copy) abort();
    if (n) memcpy(copy, p, n);
    return copy;
}

/* On Blood's thread: say what is asked, and wait for the reply. */
static uint64_t zb_ask(const uint8_t *p, size_t n) {
    zb_call *call = zb_mine;
    zb_take_lock(&call->lock);
    free(call->bytes);
    call->bytes = zb_copy(p, n);
    call->size = n;
    call->state = ZB_BLOOD_ASKS;
    zb_ring(&call->bell);
    while (call->state != ZB_BLOOD_RUNS) zb_wait(&call->bell, &call->lock);
    zb_give_lock(&call->lock);
    return call->size;
}

static void zb_fetch(uint8_t *p, size_t n) {
    if (n && n <= zb_mine->size) memcpy(p, zb_mine->bytes, n);
}

static ZB_THREAD_OF_ITS_OWN zb_runs(void *given) {
    zb_call *call = given;
    zb_mine = call;
    ZR_thread_enter();
    uint8_t *message = call->bytes;
    size_t size = call->size;
    call->bytes = NULL;
    int64_t n = call->run(message, size);
    free(message);
    if (zb_read_trap(call->text, sizeof call->text)) n = -1;
    uint8_t *answer = NULL;
    if (n > 0) {
        answer = malloc((size_t) n);
        if (!answer) abort();
        ZI_take(answer, (size_t) n);
    }
    ZR_thread_leave();
    zb_take_lock(&call->lock);
    free(call->bytes);
    call->bytes = answer;
    call->size = n > 0 ? (size_t) n : 0;
    call->result = n;
    call->state = ZB_BLOOD_ENDED;
    zb_ring(&call->bell);
    zb_give_lock(&call->lock);
    return ZB_ENDED;
}

/* On Zeno's: wait until Blood asks, or ends. What is given back is the
   size of an answer, -1 when Blood stopped, and -2 less the size of what
   is asked when it asks. */
static int64_t zb_turn(zb_call *call) {
    zb_take_lock(&call->lock);
    while (call->state == ZB_BLOOD_RUNS) zb_wait(&call->bell, &call->lock);
    int state = call->state;
    zb_give_lock(&call->lock);
    free(zb_bytes);
    zb_bytes = call->bytes;
    zb_size = call->size;
    call->bytes = NULL;
    if (state == ZB_BLOOD_ASKS) return -2 - (int64_t) zb_size;
#if defined(_WIN32)
    WaitForSingleObject(call->thread, INFINITE);
    CloseHandle(call->thread);
#else
    pthread_join(call->thread, NULL);
#endif
    int64_t result = call->result;
    zb_stop = result < 0;
    if (zb_stop) memcpy(zb_text, call->text, sizeof zb_text);
    zb_pile = call->below;
    zb_lock_end(&call->lock);
    zb_bell_end(&call->bell);
    free(call);
    return result;
}

static int64_t zb_start(zb_call_of_blood run, const uint8_t *p, size_t n) {
    ZI_hook((uint64_t) (uintptr_t) zb_ask, (uint64_t) (uintptr_t) zb_fetch);
    zb_call *call = calloc(1, sizeof *call);
    if (!call) abort();
    call->run = run;
    call->bytes = zb_copy(p, n);
    call->size = n;
    call->below = zb_pile;
    zb_lock_new(&call->lock);
    zb_bell_new(&call->bell);
    zb_pile = call;
#if defined(_WIN32)
    call->thread = CreateThread(NULL, 8 << 20, zb_runs, call, STACK_SIZE_PARAM_IS_A_RESERVATION, NULL);
    bool started = call->thread != NULL;
#else
    pthread_attr_t how;
    pthread_attr_init(&how);
    pthread_attr_setstacksize(&how, 8 << 20);
    bool started = pthread_create(&call->thread, &how, zb_runs, call) == 0;
    pthread_attr_destroy(&how);
#endif
    if (!started) {
        zb_pile = call->below;
        free(call->bytes);
        free(call);
        snprintf(zb_text, sizeof zb_text, "no thread could be started for it");
        zb_stop = true;
        return -1;
    }
    return zb_turn(call);
}

int64_t ZB_reply(const uint8_t *p, size_t n) {
    zb_call *call = zb_pile;
    zb_take_lock(&call->lock);
    call->bytes = zb_copy(p, n);
    call->size = n;
    call->state = ZB_BLOOD_RUNS;
    zb_ring(&call->bell);
    zb_give_lock(&call->lock);
    return zb_turn(call);
}

/* An answer of a call run on a thread is here. Another call's is in the
   library, and `zb_forget` leaves none here that could be taken for it. */
static void zb_forget(void) {
    free(zb_bytes);
    zb_bytes = NULL;
}

void ZB_take(uint8_t *p, size_t n) {
    if (!zb_bytes) {
        ZI_take(p, n);
    } else if (n && n <= zb_size) {
        memcpy(p, zb_bytes, n);
    }
}
