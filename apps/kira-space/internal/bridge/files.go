package bridge

import (
	"os"
	"path/filepath"
	"strings"

	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/shell"
)

// Wire shapes, byte for byte as the renderer's protocol declares them.
type FilesChooseSaveArgs struct {
	DefaultName string `json:"defaultName"`
}
type FilesChooseSaveResult struct {
	Canceled bool    `json:"canceled"`
	FilePath *string `json:"filePath"`
}

type FileFilter struct {
	Name       string   `json:"name"`
	Extensions []string `json:"extensions"`
}
type FilesChooseOpenArgs struct {
	Filters []FileFilter `json:"filters,omitempty"`
	Title   string       `json:"title,omitempty"`
}
type ChosenFile struct {
	Path string `json:"path"`
	Name string `json:"name"`
	Size int64  `json:"size"`
}
type FilesChooseOpenManyResult struct {
	Canceled bool         `json:"canceled"`
	Files    []ChosenFile `json:"files"`
}
type FilesChooseOpenResult struct {
	Canceled bool        `json:"canceled"`
	File     *ChosenFile `json:"file"`
}

// SaveFileRequest / OpenFileRequest are the platform-neutral asks.
type SaveFileRequest struct{ Directory, Filename string }
type OpenFileRequest struct{ Title, FilterName, FilterPattern string }

type OpenFilesRequest struct{ Title, FilterName, FilterPattern string }

// OpenDirectoryRequest is OpenFileRequest without filters.
type OpenDirectoryRequest struct{ Title string }

// Dialogs is the native-dialog seam; every method returns "" for a cancelled dialog, Wails' only
// cancel signal.
type Dialogs interface {
	SaveFile(req SaveFileRequest) (string, error)
	OpenFile(req OpenFileRequest) (string, error)
	OpenFiles(req OpenFilesRequest) ([]string, error)
	OpenDirectory(req OpenDirectoryRequest) (string, error)
}

type FilesService struct {
	Dialogs Dialogs
}

// ChooseSave takes filepath.Base of the suggested name: an S3 key's '/' would read as a
// subdirectory.
func (s *FilesService) ChooseSave(args FilesChooseSaveArgs) (FilesChooseSaveResult, error) {
	if args.DefaultName == "" {
		return FilesChooseSaveResult{}, ipcerr.Required("defaultName")
	}
	path, err := s.Dialogs.SaveFile(SaveFileRequest{
		Directory: downloadsDir(),
		Filename:  filepath.Base(args.DefaultName),
	})
	if err != nil {
		return FilesChooseSaveResult{}, ipcerr.InternalErr(err)
	}
	if path == "" {
		return FilesChooseSaveResult{Canceled: true}, nil
	}
	return FilesChooseSaveResult{Canceled: false, FilePath: &path}, nil
}

func (s *FilesService) ChooseOpen(args FilesChooseOpenArgs) (FilesChooseOpenResult, error) {
	req := OpenFileRequest{Title: args.Title}
	if name, pattern, ok := wailsFilter(args.Filters); ok {
		req.FilterName, req.FilterPattern = name, pattern
	}

	path, err := s.Dialogs.OpenFile(req)
	if err != nil {
		return FilesChooseOpenResult{}, ipcerr.InternalErr(err)
	}
	if path == "" {
		return FilesChooseOpenResult{Canceled: true}, nil
	}

	info, err := fileservice.Host().Stat(path)
	if err != nil {
		return FilesChooseOpenResult{}, ipcerr.T(ipcerr.CodeInternal, "backend.studio.file.readFailed.error", map[string]string{"path": path, "detail": err.Error()})
	}
	return FilesChooseOpenResult{
		Canceled: false,
		File:     &ChosenFile{Path: path, Name: filepath.Base(path), Size: info.Size},
	}, nil
}

func (s *FilesService) ChooseOpenMany(args FilesChooseOpenArgs) (FilesChooseOpenManyResult, error) {
	req := OpenFilesRequest{Title: args.Title}
	if name, pattern, ok := wailsFilter(args.Filters); ok {
		req.FilterName, req.FilterPattern = name, pattern
	}
	paths, err := s.Dialogs.OpenFiles(req)
	if err != nil {
		return FilesChooseOpenManyResult{}, ipcerr.InternalErr(err)
	}
	if len(paths) == 0 {
		return FilesChooseOpenManyResult{Canceled: true}, nil
	}
	files := make([]ChosenFile, 0, len(paths))
	for _, path := range paths {
		info, err := fileservice.Host().Stat(path)
		if err != nil {
			return FilesChooseOpenManyResult{}, ipcerr.T(ipcerr.CodeInternal, "backend.studio.file.readFailed.error", map[string]string{"path": path, "detail": err.Error()})
		}
		files = append(files, ChosenFile{Path: path, Name: filepath.Base(path), Size: info.Size})
	}
	return FilesChooseOpenManyResult{Files: files}, nil
}

// FilesChooseFolderArgs and FilesChooseFolderResult are the folder picker call; cancel is Path ==
// nil.
type FilesChooseFolderArgs struct {
	Title string `json:"title,omitempty"`
}
type FilesChooseFolderResult struct {
	Canceled bool    `json:"canceled"`
	Path     *string `json:"path"`
}

func (s *FilesService) ChooseFolder(args FilesChooseFolderArgs) (FilesChooseFolderResult, error) {
	path, canceled, err := shell.ChooseFolder(func(title string) (string, error) {
		return s.Dialogs.OpenDirectory(OpenDirectoryRequest{Title: title})
	}, args.Title)
	if err != nil {
		return FilesChooseFolderResult{}, err
	}
	if canceled {
		return FilesChooseFolderResult{Canceled: true}, nil
	}
	return FilesChooseFolderResult{Canceled: false, Path: &path}, nil
}

// wailsFilter flattens per-group filters into the one extension set Wails' macOS open panel
// applies.
func wailsFilter(filters []FileFilter) (name, pattern string, ok bool) {
	if len(filters) == 0 {
		return "", "", false
	}
	var patterns []string
	for _, f := range filters {
		for _, ext := range f.Extensions {
			if ext == "*" {
				return "", "", false
			}
			patterns = append(patterns, "*."+ext)
		}
	}
	if len(patterns) == 0 {
		return "", "", false
	}
	return filters[0].Name, strings.Join(patterns, ";"), true
}

// downloadsDir substitutes Electron's downloads path; Wails' EnvironmentManager has no path API.
func downloadsDir() string {
	home, err := os.UserHomeDir()
	if err != nil {
		return ""
	}
	return filepath.Join(home, "Downloads")
}
