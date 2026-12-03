package configsync

import (
	"path/filepath"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// HasBase reports whether the shared repo last delivered module/file: its base copy exists under
// .sync; with a base, pulls keep merging.
func HasBase(home, module, file string) bool {
	_, err := fileservice.Host().Lstat(filepath.Join(syncDir(home), baseDir, module, file))
	return err == nil
}
