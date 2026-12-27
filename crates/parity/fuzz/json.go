package main

import (
	"encoding/binary"
	"encoding/json"
	"math/rand/v2"
	"reflect"
	"strings"

	"github.com/justinthevoid/recipe/internal/formats/np3"
	"github.com/justinthevoid/recipe/internal/formats/xmp"
	"github.com/justinthevoid/recipe/internal/models"
)

// edited changes a parsed preset the way the website's editor does: as JSON.
func edited(r *rand.Rand, np3Seeds, xmpSeeds [][]byte) []byte {
	var recipe *models.UniversalRecipe
	var err error
	switch r.IntN(6) {
	case 0:
		recipe, err = xmp.Parse(pick(r, xmpSeeds))
	case 1:
		recipe, err = xmp.Parse(buildXMP(r))
	case 2:
		recipe, err = np3.Parse(mutateNP3(r, np3Seeds))
	case 3:
		recipe = &models.UniversalRecipe{}
	default:
		recipe, err = np3.Parse(pick(r, np3Seeds))
	}
	if err != nil {
		recipe = &models.UniversalRecipe{Name: "New"}
	}
	value := reflect.ValueOf(recipe).Elem()
	for range r.IntN(5) {
		change(r, value.Field(r.IntN(value.NumField())))
	}
	if recipe.Metadata != nil {
		recipe.Metadata = nil
	}
	data, err := json.Marshal(recipe)
	if err != nil {
		return []byte("{}")
	}
	return data
}

// edit asks for a few changes to the file itself, which keeps its other bytes.
func edit(r *rand.Rand, seeds [][]byte) []byte {
	data := pick(r, seeds)
	if r.IntN(3) > 0 {
		data = mutateNP3(r, seeds)
	}
	overlay := map[string]any{}
	description := reflect.TypeFor[models.UniversalRecipe]()
	names := []string{
		"Name", "Description", "Contrast", "Highlights", "Shadows", "Whites", "Blacks", "Saturation", "Sharpness", "Clarity",
		"MidRangeSharpening", "Red", "Magenta", "ColorGrading", "PointCurve", "Vibrance",
	}
	for range r.IntN(4) {
		field, _ := description.FieldByName(pick(r, names))
		value := reflect.New(field.Type).Elem()
		change(r, value)
		if (value.Kind() == reflect.Pointer && value.IsNil()) || (value.Kind() == reflect.Slice && value.Len() == 0) {
			continue // JSON does not say whether a field is absent or empty.
		}
		overlay[strings.Split(field.Tag.Get("json"), ",")[0]] = value.Interface()
	}
	text, err := json.Marshal(overlay)
	if err != nil {
		text = []byte("{}")
	}
	out := binary.LittleEndian.AppendUint32(nil, uint32(len(text)))
	return append(append(out, text...), data...)
}

func change(r *rand.Rand, v reflect.Value) {
	switch v.Kind() {
	case reflect.Int:
		n := int64(r.IntN(201) - 100)
		switch r.IntN(12) {
		case 0:
			n = pick(r, []int64{-1 << 63, 1<<63 - 1, -1 << 31, 1 << 31, 1000, -1000, 127, 128, -128, -129, 101, -101, 360, 361, 1 << 53})
		case 1:
			n = int64(r.IntN(400))
		}
		v.SetInt(n)
	case reflect.Float64:
		v.SetFloat(pick(r, []float64{0, 0.125, -0.125, 0.375, 1, -5, 5, 5.1, -5.1, 1e300, -1e300, 5e-324, r.Float64()*10 - 5}))
	case reflect.Bool:
		v.SetBool(!v.Bool())
	case reflect.String:
		v.SetString(oddText(r))
	case reflect.Pointer:
		if r.IntN(4) == 0 {
			v.SetZero()
			return
		}
		v.Set(reflect.New(v.Type().Elem()))
		change(r, v.Elem())
	case reflect.Struct:
		for i := range v.NumField() {
			if r.IntN(2) == 0 {
				change(r, v.Field(i))
			}
		}
	case reflect.Slice:
		if v.Type().Elem().Kind() != reflect.Struct {
			return
		}
		n := pick(r, []int{0, 1, 2, 2, 3, 5, 16, 20, 21, 60, 256, 300})
		v.Set(reflect.MakeSlice(v.Type(), n, n))
		sorted, wild := r.IntN(5) > 0, r.IntN(12) == 0
		for i := range n {
			point := v.Index(i).Addr().Interface().(*models.ToneCurvePoint)
			point.Input, point.Output = r.IntN(256), r.IntN(256)
			if sorted {
				point.Input = min(255, i*255/max(1, n-1))
			}
			if wild && r.IntN(4) == 0 {
				change(r, reflect.ValueOf(point).Elem())
			}
		}
	}
}
