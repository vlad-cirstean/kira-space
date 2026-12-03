package kafka_test

import (
	"os"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/testsupport"
)

// TestMain tears down the shared container once after all tests, not in a test's t.Cleanup.
func TestMain(m *testing.M) {
	testsupport.Prewarm("kafka", "kafkasasl")
	code := m.Run()
	testsupport.StopConcurrently(testsupport.StopKafka, testsupport.StopKafkaSasl)
	os.Exit(code)
}
