#![deny(unsafe_code)]
use super::*;
impl Roster {
    pub(in super::super) fn tab_labels(&self, l: UiLang) -> [&'static str; 6] {
        [
            l.tr("Desk", "Пульт"),
            l.tr("Inbox", "Входящие"),
            l.tr("Tasks", "Задачи"),
            l.tr("Pocket", "Карман"),
            l.tr("History", "История"),
            l.tr("Automations", "Автоматика"),
        ]
    }
    pub(in super::super) fn active_tab(&self) -> usize {
        if self.pocket_active {
            3
        } else if self.inbox_active {
            1
        } else if self.tasks_active {
            2
        } else {
            match self.tab {
                Tab::Other => 0,
                Tab::History => 4,
                Tab::Automation => 5,
            }
        }
    }
    pub(in super::super) fn tab_counts(&self) -> [usize; 6] {
        #[cfg(test)]
        if let Some(counts) = self.fixture_counts {
            return counts;
        }
        let b = self.badges();
        [
            0,
            b.unread_inbox_count.max(b.waiting_count) as usize,
            self.tasks.count(),
            self.pult.stage.pocket.search(None, None, "").count(),
            0,
            self.automation.count(),
        ]
    }
}
