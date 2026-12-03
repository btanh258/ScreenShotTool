#include <stddef.h>
#include <stdint.h>
#include <string.h>
#include "webp/decode.h"
#include "webp/demux.h"

/* Flatten an animated input to its first composited frame, like the legacy editor. */
uint8_t* ScreenShotToolDecodeBGRAInto(const uint8_t* bytes, size_t size, uint8_t* pixels,
                                     size_t pixel_bytes, int stride) {
  const WebPData data = {bytes, size};
  WebPBitstreamFeatures features;
  WebPAnimDecoderOptions options;
  WebPAnimInfo info;
  uint8_t* frame = NULL;
  int timestamp;
  uint32_t row;
  size_t row_bytes;
  int result = 0;

  if (WebPGetFeatures(bytes, size, &features) != VP8_STATUS_OK) return NULL;
  if (!features.has_animation)
    return WebPDecodeBGRAInto(bytes, size, pixels, pixel_bytes, stride);

  if (!WebPAnimDecoderOptionsInit(&options)) return NULL;
  options.color_mode = MODE_BGRA;
  WebPAnimDecoder* decoder = WebPAnimDecoderNew(&data, &options);
  if (decoder == NULL) return NULL;
  if (WebPAnimDecoderGetInfo(decoder, &info) && stride > 0) {
    row_bytes = (size_t)info.canvas_width * 4;
    if (row_bytes <= (size_t)stride && info.canvas_height <= pixel_bytes / (size_t)stride &&
        WebPAnimDecoderGetNext(decoder, &frame, &timestamp)) {
      for (row = 0; row < info.canvas_height; row++)
        memcpy(pixels + row * (size_t)stride, frame + row * row_bytes, row_bytes);
      result = 1;
    }
  }
  WebPAnimDecoderDelete(decoder);
  return result ? pixels : NULL;
}
