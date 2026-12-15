/* Aulo's build settings for LAME, for the 64-bit Apple and MSVC compilers it ships with. */
#ifndef AULO_LAME_CONFIG_H
#define AULO_LAME_CONFIG_H

#include <stdint.h>

#define STDC_HEADERS 1
#define HAVE_ERRNO_H 1
#define HAVE_FCNTL_H 1
#define HAVE_INTTYPES_H 1
#define HAVE_LIMITS_H 1
#define HAVE_STDINT_H 1
#define HAVE_STRCHR 1
#define HAVE_MEMCPY 1

#define PACKAGE "lame"
#define LAME_LIBRARY_BUILD 1
#define TAKEHIRO_IEEE754_HACK 1
#define USE_FAST_LOG 1

/* Every 64-bit Intel and AMD processor has SSE2. */
#if defined(_M_X64) || defined(__x86_64__)
#define HAVE_XMMINTRIN_H 1
#endif

typedef float ieee754_float32_t;
typedef double ieee754_float64_t;
typedef long double ieee854_float80_t;

#endif
