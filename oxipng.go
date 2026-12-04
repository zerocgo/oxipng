package oxipng

import (
	"bytes"
	stdimage "image"
)

// DefaultOptions returns balanced lossless PNG optimization options
// (preset level 2, safe metadata stripping, and all lossless reductions enabled).
func DefaultOptions() Options {
	return Options{
		Level:              2,
		Strip:              StripChunksSafe{},
		BitDepthReduction:  true,
		ColorTypeReduction: true,
		PaletteReduction:   true,
		GrayscaleReduction: true,
	}
}

// MaxOptions returns aggressive PNG optimization options
// (preset level 6, all ancillary chunks stripped, transparent pixels optimized,
// and all lossless reductions enabled).
func MaxOptions() Options {
	opts := DefaultOptions()
	opts.Level = 6
	opts.Strip = StripChunksAll{}
	opts.OptimizeAlpha = true
	return opts
}

// Optimize losslessly optimizes a PNG byte slice and returns a Go-owned copy.
func Optimize(pngData []byte, opts Options) ([]byte, error) {
	ob, err := OptimizeFromMemory(pngData, opts)
	if err != nil {
		return nil, err
	}
	defer ob.Close()
	return bytes.Clone(ob.Bytes()), nil
}

// EncodeNRGBA encodes an *image.NRGBA directly into an optimized PNG byte slice.
func EncodeNRGBA(img *stdimage.NRGBA, opts Options) ([]byte, error) {
	if img == nil {
		return nil, OxipngErrorInvalidDimensions{Width: 0, Height: 0}
	}
	bounds := img.Bounds()
	w, h := bounds.Dx(), bounds.Dy()
	if w <= 0 || h <= 0 {
		return nil, OxipngErrorInvalidDimensions{Width: 0, Height: 0}
	}

	rowBytes := w * 4
	var rgba []byte
	if img.Stride == rowBytes && len(img.Pix) >= h*rowBytes {
		rgba = img.Pix[:h*rowBytes]
	} else {
		rgba = make([]byte, h*rowBytes)
		for y := range h {
			srcOff := y * img.Stride
			dstOff := y * rowBytes
			copy(rgba[dstOff:dstOff+rowBytes], img.Pix[srcOff:srcOff+rowBytes])
		}
	}

	ob, err := OptimizeRgba(uint32(w), uint32(h), rgba, opts)
	if err != nil {
		return nil, err
	}
	defer ob.Close()
	return bytes.Clone(ob.Bytes()), nil
}
