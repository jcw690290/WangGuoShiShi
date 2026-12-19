#ifndef WGSS_H
#define WGSS_H
/* Single-use Core32 ABI. Input is compact, validated host JSON. The reader
   walks spans without allocation. Field names in this API are ASCII. */
#include <stddef.h>
#include <stdint.h>
typedef struct {
  const char *p, *end;
} Json;
static char input[1572864], output[1572864];
static unsigned used;
#define EXPORT(name) __attribute__((export_name(#name)))
__attribute__((import_module("wgss_host_v1"),
               import_name("random_u64"))) uint64_t
wgss_random(void);
EXPORT(wgss_alloc) char *wgss_alloc(unsigned n) {
  return n <= sizeof input ? input : 0;
}
EXPORT(wgss_response_ptr) char *wgss_response_ptr(void) { return output; }
EXPORT(wgss_response_len) unsigned wgss_response_len(void) { return used; }
static void write_bytes(const char *p, size_t n) {
  if (n > sizeof output - used)
    __builtin_trap();
  while (n--)
    output[used++] = *p++;
}
#define PUT(s) write_bytes(s, sizeof(s) - 1)
static void number(uint64_t n) {
  char buf[20];
  int i = 20;
  do {
    buf[--i] = '0' + n % 10;
    n /= 10;
  } while (n);
  write_bytes(buf + i, 20 - i);
}
static int equal(Json j, const char *s) {
  while (j.p != j.end && *s && *j.p == *s) {
    j.p++;
    s++;
  }
  return j.p == j.end && !*s;
}
static const char *skip(const char *p, const char *end) {
  int depth = 0, quoted = 0;
  while (p < end) {
    char c = *p;
    if (quoted) {
      if (c == '\\') {
        p++;
        if (p == end)
          __builtin_trap();
      } else if (c == '"')
        quoted = 0;
    } else if (c == '"')
      quoted = 1;
    else if (c == '{' || c == '[')
      depth++;
    else if (c == '}' || c == ']') {
      if (!depth)
        break;
      depth--;
    } else if (!depth && (c == ',' || c == ':'))
      break;
    p++;
  }
  return p;
}
static Json find(Json obj, const char *key, int only) {
  if (obj.p != obj.end && *obj.p == '{') {
    const char *p = obj.p + 1, *end = obj.end - 1;
    while (p < end) {
      const char *colon = skip(p, end);
      if (colon == end)
        break;
      const char *next = skip(colon + 1, end);
      if (equal((Json){p, colon}, key) &&
          (!only || (p == obj.p + 1 && next == end)))
        return (Json){colon + 1, next};
      if (next == end)
        break;
      p = next + 1;
    }
  }
  return (Json){0, 0};
}
#define FIELD(j, k) find(j, "\"" k "\"", 0)
#define IS(j, k) equal(j, "\"" k "\"")
static int unsigned_field(Json j, const char *key, uint32_t *out) {
  Json v = find(j, key, 1);
  if (v.p == v.end)
    return 0;
  uint64_t x = 0;
  while (v.p < v.end) {
    unsigned digit = *v.p++ - '0';
    if (digit > 9)
      return 0;
    x = x * 10 + digit;
    if (x > UINT32_MAX)
      return 0;
  }
  *out = x;
  return 1;
}
static void read_null(void) { PUT("{\"status\":\"applied\",\"result\":null}"); }
static void fault(void) {
  PUT("{\"status\":\"fault\",\"reason\":\"invalid data\"}");
}
#define REJECT(reason_text)                                                    \
  PUT("{\"status\":\"rejected\",\"reason\":\"" reason_text "\"}")
#define WGSS_PLUGIN(handle)                                                    \
  EXPORT(wgss_call) int wgss_call(char *p, unsigned n) {                       \
    if (p != input || n > sizeof input)                                        \
      return 1;                                                                \
    handle((Json){p, p + n});                                                  \
    return 0;                                                                  \
  }
#endif
