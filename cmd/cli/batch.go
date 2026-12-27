package main

import (
	"fmt"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"sync"
	"sync/atomic"
	"time"

	"github.com/justinthevoid/recipe/internal/converter"
	"github.com/spf13/cobra"
)

// BatchFlags holds all flags for batch processing mode
type BatchFlags struct {
	To                 string
	From               string
	OutputDir          string
	Parallel           int
	Verbose            bool
	JSON               bool
	ContinueOnError    bool
	FailFast           bool
	Overwrite          bool
	XMPRawStatTransfer bool
	Engine             string
}

var batchCmd = &cobra.Command{
	Use:   "batch [pattern]",
	Short: "Convert multiple files in batch using glob patterns",
	Long: `Convert multiple preset files in parallel using glob patterns.

The CLI auto-detects the source format from the file extension.
You must specify the target format with --to.

XMP→NP3 matches the look's colors and adds a recipe card. Set the card's
white balance, exposure compensation and Active D-Lighting on the camera.

Examples:
  recipe batch *.xmp --to np3
  recipe batch presets/**/*.xmp --to np3 --output-dir converted
  recipe batch *.xmp --to np3 --parallel 8 --overwrite
  recipe batch testdata/xmp/*.xmp --to np3 --json`,
	Args: cobra.ExactArgs(1),
	RunE: runBatch,
}

func init() {
	rootCmd.AddCommand(batchCmd)

	// Required flags
	batchCmd.Flags().StringP("to", "t", "", "Target format (required): np3 or xmp")
	batchCmd.MarkFlagRequired("to")

	// Optional flags
	batchCmd.Flags().StringP("from", "f", "", "Source format (auto-detected if omitted)")
	batchCmd.Flags().String("output-dir", "", "Output directory for converted files")
	batchCmd.Flags().IntP("parallel", "p", 0, "Number of parallel workers (default: NumCPU)")
	batchCmd.Flags().Bool("verbose", false, "Enable verbose logging")
	batchCmd.Flags().Bool("json", false, "Output results as JSON")
	batchCmd.Flags().Bool("continue-on-error", true, "Continue processing on errors")
	batchCmd.Flags().Bool("fail-fast", false, "Stop on first error")
	batchCmd.Flags().Bool("overwrite", false, "Overwrite existing output files")
	batchCmd.Flags().String("engine", engineDefault, "Conversion engine: default, classic or v5. See recipe help convert.")
	batchCmd.Flags().Bool("xmp-raw-stat-transfer", false, "Transfer NP3 parameters directly to XMP without visual calibration.")
}

func runBatch(cmd *cobra.Command, args []string) error {
	pattern := args[0]

	// Parse flags
	flags := BatchFlags{
		To:                 mustGetString(cmd, "to"),
		From:               mustGetString(cmd, "from"),
		OutputDir:          mustGetString(cmd, "output-dir"),
		Parallel:           mustGetInt(cmd, "parallel"),
		Verbose:            mustGetBool(cmd, "verbose"),
		JSON:               isJSONMode(cmd), // Use unified helper
		ContinueOnError:    mustGetBool(cmd, "continue-on-error"),
		FailFast:           mustGetBool(cmd, "fail-fast"),
		Overwrite:          mustGetBool(cmd, "overwrite"),
		XMPRawStatTransfer: mustGetBool(cmd, "xmp-raw-stat-transfer"),
		Engine:             mustGetString(cmd, "engine"),
	}

	// Validate target format
	if err := validateFormat(flags.To); err != nil {
		return err
	}

	// Expand glob pattern
	files, err := filepath.Glob(pattern)
	if err != nil {
		return fmt.Errorf("invalid glob pattern: %w", err)
	}
	if len(files) == 0 {
		return fmt.Errorf("no files match pattern: %s", pattern)
	}

	// Process batch
	result, err := processBatch(files, flags)
	if err != nil {
		return err
	}

	// Display result using unified output function
	outputBatchResult(*result, flags.JSON)

	// Exit code 1 if any errors
	if result.ErrorCount > 0 {
		return fmt.Errorf("batch completed with %d errors", result.ErrorCount)
	}

	return nil
}

// processBatch processes all files using a worker pool pattern
func processBatch(files []string, flags BatchFlags) (*BatchResult, error) {
	// Start timing for batch processing
	startTime := time.Now()

	// Log batch start
	logger.Info("starting batch conversion",
		"count", len(files),
		"target", flags.To)

	// Determine worker pool size
	numWorkers := workerCount(flags.Parallel, len(files))
	logger.Debug("worker pool configured", "workers", numWorkers)

	// Channels for work distribution
	jobs := make(chan batchJob, len(files))
	results := make(chan ConversionResult, len(files))
	stopChan := make(chan struct{})

	// Progress tracking
	var processed atomic.Int32
	total := len(files)

	// Worker pool
	var wg sync.WaitGroup
	for i := 0; i < numWorkers; i++ {
		wg.Add(1)
		go worker(jobs, results, stopChan, flags, &processed, total, &wg)
	}

	// Distribute work
	for _, job := range batchJobs(files, flags) {
		jobs <- job
	}
	close(jobs)

	// Wait for completion
	wg.Wait()
	close(results)
	close(stopChan)

	// Aggregate results
	result := aggregateResults(results, total)
	result.DurationMs = time.Since(startTime).Milliseconds()

	// Log batch completion
	logger.Info("batch complete",
		"success", result.SuccessCount,
		"error", result.ErrorCount,
		"duration_ms", result.DurationMs)

	return result, nil
}

// batchJob is one file of a batch. sameOutput is the earlier file that has the
// same output, if there is one. Only the first is converted.
type batchJob struct {
	input, sameOutput string
}

func batchJobs(files []string, flags BatchFlags) []batchJob {
	first := make(map[string]string, len(files))
	jobs := make([]batchJob, len(files))
	for i, file := range files {
		jobs[i].input = file
		// Files without a known format have no output.
		if _, err := detectFormat(file); flags.From == "" && err != nil {
			continue
		}
		output := batchOutputPath(file, flags)
		// These systems treat A.np3 and a.np3 as one file.
		if runtime.GOOS == "windows" || runtime.GOOS == "darwin" {
			output = strings.ToLower(output)
		}
		if other, ok := first[output]; ok {
			jobs[i].sameOutput = other
		} else {
			first[output] = file
		}
	}
	return jobs
}

// batchOutputPath puts the output in --output-dir, or next to the input.
func batchOutputPath(inputPath string, flags BatchFlags) string {
	if flags.OutputDir == "" {
		return generateOutputPath(inputPath, flags.To)
	}
	return filepath.Join(flags.OutputDir, generateOutputPath(filepath.Base(inputPath), flags.To))
}

// workerCount returns the number of workers for a batch. Zero and below mean
// one per CPU. More workers than files would only use memory.
func workerCount(parallel, files int) int {
	if parallel <= 0 {
		parallel = runtime.NumCPU()
	}
	return min(parallel, files)
}

// worker processes files from the jobs channel
func worker(
	jobs <-chan batchJob,
	results chan<- ConversionResult,
	stopChan <-chan struct{},
	flags BatchFlags,
	processed *atomic.Int32,
	total int,
	wg *sync.WaitGroup,
) {
	defer wg.Done()

	for job := range jobs {
		// Check for stop signal (fail-fast mode)
		select {
		case <-stopChan:
			return
		default:
		}

		// Process single file
		result := convertSingleFileForBatch(job, flags)
		results <- result

		// Update progress
		p := processed.Add(1)

		// Log per-file progress in verbose mode
		logger.Debug("processing file",
			"index", p,
			"total", total,
			"file", job.input)

		if !flags.JSON {
			fmt.Fprintf(os.Stderr, "\rProcessing %d/%d files...", p, total)
		}

		// Fail-fast mode: signal stop on error
		if flags.FailFast && !result.Success {
			return
		}
	}
}

// convertSingleFileForBatch converts a single file and returns the result
func convertSingleFileForBatch(job batchJob, flags BatchFlags) ConversionResult {
	start := time.Now()
	inputPath := job.input

	result := ConversionResult{
		Input:        inputPath,
		TargetFormat: flags.To,
	}

	// Auto-detect source format if not specified
	sourceFormat := flags.From
	if sourceFormat == "" {
		var err error
		sourceFormat, err = detectFormat(inputPath)
		if err != nil {
			result.Error = fmt.Sprintf("auto-detect failed: %v", err)
			result.DurationMs = time.Since(start).Milliseconds()
			return result
		}
	} else {
		// Validate explicit source format
		if err := validateFormat(sourceFormat); err != nil {
			result.Error = fmt.Sprintf("invalid source format: %v", err)
			result.DurationMs = time.Since(start).Milliseconds()
			return result
		}
	}
	result.SourceFormat = sourceFormat

	// Generate output path
	outputPath := batchOutputPath(inputPath, flags)
	result.Output = outputPath
	if job.sameOutput != "" {
		result.Error = job.sameOutput + " has the same output file"
		result.DurationMs = time.Since(start).Milliseconds()
		return result
	}

	// Check overwrite protection
	if err := checkOutputExists(outputPath, flags.Overwrite); err != nil {
		result.Error = "file already exists"
		result.DurationMs = time.Since(start).Milliseconds()
		return result
	}

	// Read input file
	inputBytes, err := os.ReadFile(inputPath)
	if err != nil {
		result.Error = fmt.Sprintf("failed to read input file: %v", err)
		result.DurationMs = time.Since(start).Milliseconds()
		return result
	}

	// Convert via single API call
	outputBytes, card, report, err := convertPreset(inputBytes, sourceFormat, flags.To, converter.ConvertOptions{
		Engine:                      flags.Engine,
		DisableXMPVisualCalibration: flags.XMPRawStatTransfer,
	}, "")
	result.Card = card
	// The batch summary lists the camera settings of every card.
	if report != "" && card == nil {
		result.Warnings = strings.Split(report, "\n")
	}
	if err != nil {
		result.Error = err.Error()
		result.DurationMs = time.Since(start).Milliseconds()
		return result
	}

	// Ensure output directory exists
	if err := ensureOutputDir(outputPath); err != nil {
		result.Error = fmt.Sprintf("failed to create output directory: %v", err)
		result.DurationMs = time.Since(start).Milliseconds()
		return result
	}

	// Write output file
	if err := os.WriteFile(outputPath, outputBytes, 0644); err != nil {
		result.Error = fmt.Sprintf("failed to write output file: %v", err)
		result.DurationMs = time.Since(start).Milliseconds()
		return result
	}

	// Success
	result.Success = true
	result.FileSizeBytes = int64(len(outputBytes))
	result.DurationMs = time.Since(start).Milliseconds()
	return result
}

// aggregateResults collects and aggregates all conversion results
func aggregateResults(results <-chan ConversionResult, expectedTotal int) *BatchResult {
	batch := &BatchResult{
		Batch:   true,
		Results: make([]ConversionResult, 0, expectedTotal),
	}

	for result := range results {
		batch.Total++
		batch.Results = append(batch.Results, result)

		if result.Success {
			batch.SuccessCount++
		} else {
			batch.ErrorCount++
		}
	}

	return batch
}

// Helper functions to safely extract flag values
func mustGetString(cmd *cobra.Command, name string) string {
	val, _ := cmd.Flags().GetString(name)
	return val
}

func mustGetInt(cmd *cobra.Command, name string) int {
	val, _ := cmd.Flags().GetInt(name)
	return val
}

func mustGetBool(cmd *cobra.Command, name string) bool {
	val, _ := cmd.Flags().GetBool(name)
	return val
}
