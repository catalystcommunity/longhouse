// Package csilservices contains the per-service implementations registered
// with the CSIL-RPC dispatcher. Each file in this package is one service
// (auth, member, task, etc.). They consume the store package directly and
// translate between the GORM-tagged DB models and the CSIL wire types.
package csilservices

import (
	"encoding/json"
	"time"

	"github.com/catalystcommunity/longhouse/api/internal/csil"
	"github.com/catalystcommunity/longhouse/api/internal/store/postgres/models"
)

// These helpers translate DB models → CSIL wire types. The DB layer carries
// time.Time + plain strings; CSIL carries instants and typed IDs.
// Optional CSIL fields use pointers; an empty string becomes nil.

func ts(t time.Time) time.Time {
	// The TypeScript client can decode only whole milliseconds.
	return t.UTC().Truncate(time.Millisecond)
}

func tsPtr(t *time.Time) *time.Time {
	if t == nil {
		return nil
	}
	v := ts(*t)
	return &v
}

func strPtrCopy(s string) *string {
	if s == "" {
		return nil
	}
	v := s
	return &v
}

func boolPtr(b bool) *bool { v := b; return &v }

// ---- Member -----------------------------------------------------------

func memberToCSIL(m *models.Member) csil.Member {
	out := csil.Member{
		MemberId:       csil.MemberID(m.MemberID),
		HouseId:        csil.HouseID(m.HouseID),
		LinkkeysDomain: m.LinkkeysDomain,
		LinkkeysUserId: m.LinkkeysUserID,
		DisplayName:    strPtrCopy(m.DisplayName),
		Email:          strPtrCopy(m.Email),
		AvatarUrl:      strPtrCopy(m.AvatarURL),
		Handle:         strPtrCopy(m.Handle),
		CreatedAt:      ts(m.CreatedAt),
		UpdatedAt:      ts(m.UpdatedAt),
		LastSeenAt:     tsPtr(m.LastSeenAt),
		DeactivatedAt:  tsPtr(m.DeactivatedAt),
	}
	if len(m.CachedPubKey) > 0 {
		key := m.CachedPubKey
		out.CachedPublicKey = &key
	}
	return out
}

func membersToCSIL(rs []models.Member) []csil.Member {
	out := make([]csil.Member, 0, len(rs))
	for i := range rs {
		out = append(out, memberToCSIL(&rs[i]))
	}
	return out
}

// ---- House ------------------------------------------------------------

func houseToCSIL(h *models.House) csil.House {
	return csil.House{
		HouseId:     csil.HouseID(h.HouseID),
		Name:        h.Name,
		Description: strPtrCopy(h.Description),
		CreatedAt:   ts(h.CreatedAt),
		UpdatedAt:   ts(h.UpdatedAt),
	}
}

// ---- Role / Skill / Group ---------------------------------------------

func roleToCSIL(r *models.Role) csil.Role {
	return csil.Role{
		RoleId:      csil.RoleID(r.RoleID),
		HouseId:     csil.HouseID(r.HouseID),
		Name:        r.Name,
		Description: strPtrCopy(r.Description),
		CreatedAt:   ts(r.CreatedAt),
		UpdatedAt:   ts(r.UpdatedAt),
	}
}

func rolesToCSIL(rs []models.Role) []csil.Role {
	out := make([]csil.Role, 0, len(rs))
	for i := range rs {
		out = append(out, roleToCSIL(&rs[i]))
	}
	return out
}

func skillToCSIL(s *models.Skill) csil.Skill {
	return csil.Skill{
		SkillId:     csil.SkillID(s.SkillID),
		HouseId:     csil.HouseID(s.HouseID),
		Name:        s.Name,
		Description: strPtrCopy(s.Description),
		CreatedAt:   ts(s.CreatedAt),
		UpdatedAt:   ts(s.UpdatedAt),
	}
}

func skillsToCSIL(rs []models.Skill) []csil.Skill {
	out := make([]csil.Skill, 0, len(rs))
	for i := range rs {
		out = append(out, skillToCSIL(&rs[i]))
	}
	return out
}

func groupToCSIL(g *models.Group) csil.Group {
	return csil.Group{
		GroupId:     csil.GroupID(g.GroupID),
		HouseId:     csil.HouseID(g.HouseID),
		Name:        g.Name,
		Description: strPtrCopy(g.Description),
		CreatedAt:   ts(g.CreatedAt),
		UpdatedAt:   ts(g.UpdatedAt),
	}
}

func groupsToCSIL(rs []models.Group) []csil.Group {
	out := make([]csil.Group, 0, len(rs))
	for i := range rs {
		out = append(out, groupToCSIL(&rs[i]))
	}
	return out
}

// ---- Project / Milestone ----------------------------------------------

func projectToCSIL(p *models.Project) csil.Project {
	out := csil.Project{
		ProjectId:   csil.ProjectID(p.ProjectID),
		HouseId:     csil.HouseID(p.HouseID),
		Name:        p.Name,
		Description: strPtrCopy(p.Description),
		Category:    p.Category,
		CreatedAt:   ts(p.CreatedAt),
		UpdatedAt:   ts(p.UpdatedAt),
	}
	if p.Status != "" {
		s := csil.ProjectStatus(p.Status)
		out.Status = &s
	}
	vis := csil.AccessLevel(visibilityOf(p.Visibility))
	out.Visibility = &vis
	if p.CreatedByMemberID != nil && *p.CreatedByMemberID != "" {
		v := csil.MemberID(*p.CreatedByMemberID)
		out.CreatedByMemberId = &v
	}
	if p.PersonalMemberID != nil {
		personal := true
		out.Personal = &personal
	}
	return out
}

func milestoneToCSIL(m *models.Milestone) csil.Milestone {
	return csil.Milestone{
		MilestoneId: csil.MilestoneID(m.MilestoneID),
		ProjectId:   csil.ProjectID(m.ProjectID),
		Label:       m.Label,
		WhenLabel:   m.WhenLabel,
		State:       csil.MilestoneState(m.State),
		Position:    int64(m.Position),
		CreatedAt:   ts(m.CreatedAt),
		UpdatedAt:   ts(m.UpdatedAt),
	}
}

func milestonesToCSIL(rs []models.Milestone) []csil.Milestone {
	out := make([]csil.Milestone, 0, len(rs))
	for i := range rs {
		out = append(out, milestoneToCSIL(&rs[i]))
	}
	return out
}

// ---- Event ------------------------------------------------------------

func eventToCSIL(e *models.Event) csil.Event {
	out := csil.Event{
		EventId:          csil.EventID(e.EventID),
		HouseId:          csil.HouseID(e.HouseID),
		OwnerMemberId:    csil.MemberID(e.OwnerMemberID),
		Title:            e.Title,
		Description:      strPtrCopy(e.Description),
		Location:         strPtrCopy(e.Location),
		StartsAt:         tsPtr(e.StartsAt),
		EndsAt:           tsPtr(e.EndsAt),
		AllDay:           boolPtr(e.AllDay),
		NextRecurrenceAt: tsPtr(e.NextRecurrenceAt),
		CreatedAt:        ts(e.CreatedAt),
		UpdatedAt:        ts(e.UpdatedAt),
	}
	out.CalendarState = strPtrCopy(e.CalendarState)
	if e.CalendarState == "remote" && out.Title == "" {
		out.Title = "Published event"
	}
	out.Timezone = strPtrCopy(e.Timezone)
	out.RecurrenceRule = strPtrCopy(e.RecurrenceRule)
	out.Revision = &e.Revision
	out.PublicationError = strPtrCopy(e.PublicationError)
	out.CalendarUnbound = boolPtr(e.CalendarUnbound)
	if e.EditPendingMemberID != nil {
		v := csil.MemberID(*e.EditPendingMemberID)
		out.EditPendingMemberId = &v
	}
	if e.ProposedByMemberID != nil {
		v := csil.MemberID(*e.ProposedByMemberID)
		out.ProposedByMemberId = &v
	}
	if e.RecurrenceFreq != nil {
		v := csil.RecurrenceFreq(*e.RecurrenceFreq)
		out.RecurrenceFreq = &v
	}
	if e.RecurrenceInterval > 0 {
		ri := int64(e.RecurrenceInterval)
		out.RecurrenceInterval = &ri
	}
	if e.RecurrenceRootEventID != nil {
		v := csil.EventID(*e.RecurrenceRootEventID)
		out.RecurrenceRootEventId = &v
	}
	if len(e.RecurrenceByWeekday) > 0 {
		w := make([]int64, len(e.RecurrenceByWeekday))
		for i, d := range e.RecurrenceByWeekday {
			w[i] = int64(d)
		}
		out.RecurrenceByWeekday = w
	}
	if e.RecurrenceBySetpos != nil {
		v := int64(*e.RecurrenceBySetpos)
		out.RecurrenceBySetpos = &v
	}
	return out
}

func eventsToCSIL(rs []models.Event) []csil.Event {
	out := make([]csil.Event, 0, len(rs))
	for i := range rs {
		out = append(out, eventToCSIL(&rs[i]))
	}
	return out
}

// calendarViewToCSIL builds the wire view for a viewer. v may be nil (viewer
// never saved a view) → an empty subscription list.
func calendarViewToCSIL(houseID, viewerMemberID string, v *models.MemberCalendarView) csil.CalendarView {
	subs := []csil.CalendarSubscription{}
	if v != nil {
		for _, sub := range v.Subscriptions {
			subs = append(subs, csil.CalendarSubscription{
				SubjectMemberId: csil.MemberID(sub.SubjectMemberID),
				Enabled:         sub.Enabled,
			})
		}
	}
	return csil.CalendarView{
		HouseId:        csil.HouseID(houseID),
		ViewerMemberId: csil.MemberID(viewerMemberID),
		Subscriptions:  subs,
	}
}

// ---- Task --------------------------------------------------------------

// taskToCSIL converts the DB task. `assignees` is passed in separately
// because the join is one extra query per task; callers that batch can
// pre-fetch and feed empty slices for tasks without assignees.
func taskToCSIL(t *models.Task, assignees []models.Member) csil.Task {
	out := csil.Task{
		TaskId:        csil.TaskID(t.TaskID),
		HouseId:       csil.HouseID(t.HouseID),
		OwnerMemberId: csil.MemberID(t.OwnerMemberID),
		Title:         t.Title,
		Description:   strPtrCopy(t.Description),
		Tag:           t.Tag,
		DueAt:         tsPtr(t.DueAt),
		DeletedAt:     tsPtr(t.DeletedAt),
		CreatedAt:     ts(t.CreatedAt),
		UpdatedAt:     ts(t.UpdatedAt),
	}
	if t.EstimateMinutes != nil {
		v := uint64(*t.EstimateMinutes)
		out.EstimateMinutes = &v
	}
	if t.AssignedToSkillID != nil {
		v := csil.SkillID(*t.AssignedToSkillID)
		out.AssignedToSkillId = &v
	}
	if t.ParentTaskID != nil {
		v := csil.TaskID(*t.ParentTaskID)
		out.ParentTaskId = &v
	}
	if t.RecurrenceRootTaskID != nil {
		v := csil.TaskID(*t.RecurrenceRootTaskID)
		out.RecurrenceRootTaskId = &v
	}
	if t.RecurrenceFreq != nil {
		v := csil.RecurrenceFreq(*t.RecurrenceFreq)
		out.RecurrenceFreq = &v
	}
	if t.RecurrenceInterval > 0 {
		ri := int64(t.RecurrenceInterval)
		out.RecurrenceInterval = &ri
	}
	if len(t.RecurrenceByWeekday) > 0 {
		w := make([]int64, len(t.RecurrenceByWeekday))
		for i, d := range t.RecurrenceByWeekday {
			w[i] = int64(d)
		}
		out.RecurrenceByWeekday = w
	}
	if t.RecurrenceBySetpos != nil {
		v := int64(*t.RecurrenceBySetpos)
		out.RecurrenceBySetpos = &v
	}
	out.NextRecurrenceAt = tsPtr(t.NextRecurrenceAt)
	if t.Status != "" {
		s := csil.TaskStatus(t.Status)
		out.Status = &s
	}
	vis := csil.AccessLevel(visibilityOf(t.Visibility))
	out.Visibility = &vis
	if len(assignees) > 0 {
		ids := make([]csil.MemberID, len(assignees))
		for i, m := range assignees {
			ids[i] = csil.MemberID(m.MemberID)
		}
		out.Assignees = ids
	}
	return out
}

// ---- Grants -----------------------------------------------------------

func taskGrantToCSIL(g *models.TaskGrant) csil.Grant {
	return csil.Grant{
		GranteeType: csil.GranteeType(g.GranteeType),
		GranteeId:   g.GranteeID,
		AccessLevel: csil.AccessLevel(g.AccessLevel),
	}
}

func taskGrantsToCSIL(rs []models.TaskGrant) []csil.Grant {
	out := make([]csil.Grant, 0, len(rs))
	for i := range rs {
		out = append(out, taskGrantToCSIL(&rs[i]))
	}
	return out
}

func projectGrantToCSIL(g *models.ProjectGrant) csil.Grant {
	return csil.Grant{
		GranteeType: csil.GranteeType(g.GranteeType),
		GranteeId:   g.GranteeID,
		AccessLevel: csil.AccessLevel(g.AccessLevel),
	}
}

func projectGrantsToCSIL(rs []models.ProjectGrant) []csil.Grant {
	out := make([]csil.Grant, 0, len(rs))
	for i := range rs {
		out = append(out, projectGrantToCSIL(&rs[i]))
	}
	return out
}

// ---- Comment / Share / Audit / TrustedDomain --------------------------

func commentToCSIL(c *models.Comment) csil.Comment {
	return csil.Comment{
		CommentId:  csil.CommentID(c.CommentID),
		HouseId:    csil.HouseID(c.HouseID),
		MemberId:   csil.MemberID(c.MemberID),
		TargetType: csil.TargetType(c.TargetType),
		TargetId:   c.TargetID,
		Body:       c.Body,
		CreatedAt:  ts(c.CreatedAt),
		UpdatedAt:  ts(c.UpdatedAt),
	}
}

func commentsToCSIL(rs []models.Comment) []csil.Comment {
	out := make([]csil.Comment, 0, len(rs))
	for i := range rs {
		out = append(out, commentToCSIL(&rs[i]))
	}
	return out
}

func notificationToCSIL(n *models.NotificationFeedItem) csil.Notification {
	out := csil.Notification{
		NotificationId: csil.NotificationID(n.NotificationID),
		HouseId:        csil.HouseID(n.HouseID),
		MemberId:       csil.MemberID(n.MemberID),
		Kind:           n.Kind,
		ActorName:      n.ActorName,
		TargetTitle:    n.TargetTitle,
		Body:           n.Body,
		Read:           n.ReadAt != nil,
		ReadAt:         tsPtr(n.ReadAt),
		CreatedAt:      ts(n.CreatedAt),
	}
	if n.ActorMemberID != nil {
		v := csil.MemberID(*n.ActorMemberID)
		out.ActorMemberId = &v
	}
	out.TargetType = n.TargetType
	out.TargetId = n.TargetID
	return out
}

func notificationsToCSIL(rs []models.NotificationFeedItem) []csil.Notification {
	out := make([]csil.Notification, 0, len(rs))
	for i := range rs {
		out = append(out, notificationToCSIL(&rs[i]))
	}
	return out
}

func shareToCSIL(s *models.Share) csil.Share {
	out := csil.Share{
		ShareId:        csil.ShareID(s.ShareID),
		HouseId:        csil.HouseID(s.HouseID),
		SharedBy:       csil.MemberID(s.SharedBy),
		LinkkeysDomain: s.LinkkeysDomain,
		LinkkeysUserId: s.LinkkeysUserID,
		ResourceType:   csil.ResourceType(s.ResourceType),
		ResourceId:     s.ResourceID,
		CreatedAt:      ts(s.CreatedAt),
		ExpiresAt:      tsPtr(s.ExpiresAt),
	}
	if s.AccessLevel != "" {
		v := csil.AccessLevel(s.AccessLevel)
		out.AccessLevel = &v
	}
	return out
}

func sharesToCSIL(rs []models.Share) []csil.Share {
	out := make([]csil.Share, 0, len(rs))
	for i := range rs {
		out = append(out, shareToCSIL(&rs[i]))
	}
	return out
}

func trustedDomainToCSIL(td *models.TrustedDomain) csil.TrustedDomain {
	return csil.TrustedDomain{
		TrustedDomainId: csil.TrustedDomainID(td.TrustedDomainID),
		HouseId:         csil.HouseID(td.HouseID),
		Domain:          td.Domain,
		CreatedAt:       ts(td.CreatedAt),
	}
}

func trustedDomainsToCSIL(rs []models.TrustedDomain) []csil.TrustedDomain {
	out := make([]csil.TrustedDomain, 0, len(rs))
	for i := range rs {
		out = append(out, trustedDomainToCSIL(&rs[i]))
	}
	return out
}

func memberAuditToCSIL(a *models.MemberAudit) csil.MemberAudit {
	out := csil.MemberAudit{
		AuditId:         csil.MemberAuditID(a.AuditID),
		HouseId:         csil.HouseID(a.HouseID),
		SubjectMemberId: csil.MemberID(a.SubjectMemberID),
		Action:          a.Action,
		CreatedAt:       ts(a.CreatedAt),
	}
	if a.ActorMemberID != nil {
		v := csil.MemberID(*a.ActorMemberID)
		out.ActorMemberId = &v
	}
	if a.TargetType != nil {
		out.TargetType = a.TargetType
	}
	if a.TargetID != nil {
		out.TargetId = a.TargetID
	}
	if a.Detail != nil {
		if b, err := json.Marshal(a.Detail); err == nil {
			s := string(b)
			out.Detail = &s
		}
	}
	return out
}

func auditsToCSIL(rs []models.MemberAudit) []csil.MemberAudit {
	out := make([]csil.MemberAudit, 0, len(rs))
	for i := range rs {
		out = append(out, memberAuditToCSIL(&rs[i]))
	}
	return out
}
