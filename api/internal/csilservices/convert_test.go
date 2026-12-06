package csilservices

import (
	"testing"
	"time"

	"github.com/catalystcommunity/longhouse/api/internal/store/postgres/models"
)

func TestTaskResponseTimestampsUseMilliseconds(t *testing.T) {
	stored := time.Date(2026, 6, 16, 22, 53, 17, 749860000, time.UTC)
	task := taskToCSIL(&models.Task{
		CreatedAt: stored, UpdatedAt: stored, DueAt: &stored, NextRecurrenceAt: &stored,
	}, nil)

	want := time.Date(2026, 6, 16, 22, 53, 17, 749000000, time.UTC)
	for name, got := range map[string]*time.Time{
		"created_at": &task.CreatedAt, "updated_at": &task.UpdatedAt,
		"due_at": task.DueAt, "next_recurrence_at": task.NextRecurrenceAt,
	} {
		if got == nil || !got.Equal(want) {
			t.Errorf("%s = %v, want %v", name, got, want)
		}
	}
	if task.DeletedAt != nil {
		t.Errorf("deleted_at = %v, want nil", task.DeletedAt)
	}
}
