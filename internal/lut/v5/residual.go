package v5

import "math"

// The residual network sees 40 local features in this exact order. Its
// output is a signed YCbCr correction gated by light and color activity.
func (p *fit) residual(x, g, grad, out vec, r response, change, shift, bend, slope float64) vec {
	c := r.chroma
	features := [40]float64{
		r.y*3 - 1.5, c * 9, r.cb * 9, r.cr * 9, r.low, r.cb / (c + .015), r.cr / (c + .015),
		r.dc * 3, r.dh * 4, r.dg * 3, r.dl * 3, r.dy * 100, change * 10, shift * 10, bend * 150, slope * 2,
	}
	effort := c * (math.Abs(r.dc) + math.Abs(r.dh) + math.Abs(r.dg) + math.Abs(r.dl))
	for k, v := range x {
		effort += math.Abs(g[k] - v)
		features[16+k] = (g[k] - v) * 27
		features[19+k] = grad[k] * 4
		features[22+k] = (r.blended[k] - g[k]) * 20
		features[25+k] = (clip(out[k]) - out[k]) * 16
		features[28+k] = clip(1 - v/.16)
		features[31+k] = clip((v - .80) / .20)
		features[34+k] = r.blur[k] * 10
		features[37+k] = r.blur2[k] * 5
	}
	first := hidden(features[:], p.Net0[:], &p.Bias0)
	second := hidden(first[:], p.Net1[:], &p.Bias1)
	var delta vec
	for i, v := range second {
		for k := range delta {
			delta[k] += v * p.Net2[i][k]
		}
	}
	color := clip(16*effort) * clip(2*(1+r.dg))
	light := clip(16 * (effort + math.Abs(change) + math.Abs(shift)))
	return rgb(delta[0]*light, delta[1]*color, delta[2]*color)
}

func hidden(input []float64, weights [][48]float64, bias *[48]float64) (out [48]float64) {
	for i, v := range input {
		if v == 0 {
			continue
		}
		row := &weights[i]
		for k := range out {
			out[k] += v * row[k]
		}
	}
	for k, v := range out {
		out[k] = math.Tanh(v + bias[k])
	}
	return out
}
