# Telegram GTK 4 — пакет передачі в розробку

Ціль: GNOME 51 (libadwaita 1.10, GTK 4.24), з оглядом на GNOME 52.

## Що в архіві

- `design-system/` — токени (`tokens.json`), брендбук (`README.md`), CSS компонентів (`components/bundle.css`) і превʼю кожного компонента.
- `mockups/` — усі макети з полотна (`*.dc.html`) і `canvas.json` з розкладкою та сторінками (Основне / Екрани / Стани).
- `assets/` — ілюстрації (sea.jpg, lake.jpg), візерунок шпалер (pattern.svg), тимчасова іконка (tg-placeholder.png — замінити перед публікацією).

Макети — HTML з інлайн-стилями. Їх відкривають у браузері як референс, а не переносять як код.

## Відповідність макетів віджетам

| Макет | GTK / libadwaita |
|---|---|
| Вікно | AdwApplicationWindow + AdwBreakpoint (≤600 px → мобільний) |
| Ліва вертикальна навігація (rail) | AdwViewSwitcherSidebar або власний віджет; на вузькому екрані AdwViewSwitcherBar |
| Список чатів | AdwSidebar (1.9+), `prefix` — пошук і історії, `suffix` — порожньо |
| Папки (Усі / Особисті / …) | AdwInlineViewSwitcher |
| Історії | горизонтальний GtkListView, AdwAvatar з CSS-кільцем |
| Розмова | AdwNavigationSplitView → content: AdwToolbarView (`extend-content-to-top-edge`) |
| Заголовок розмови, закріплене | AdwHeaderBar + верхня панель AdwToolbarView, напівпрозорий фон без розмиття |
| Стрічка | GtkListView (reverse), бульбашки — власний віджет |
| Шпалери | CSS `background-image`: градієнт + pattern.svg |
| Поле вводу | нижня панель AdwToolbarView: GtkTextView у пігулці, кнопки `.circular` |
| Кругле відео | GtkVideo + GtkGraphicsOffload, CSS `border-radius: 50%` |
| Голосове | власний віджет хвилі, GStreamer |
| Реакції | GtkFlowBox з кнопками-пігулками |
| Контекстне меню | GtkPopoverMenu, рядок реакцій — custom child |
| Тости | AdwToastOverlay |
| Немає мережі | AdwBanner |
| Порожні стани | AdwStatusPage |
| Налаштування | AdwPreferencesDialog / AdwPreferencesPage, рядки з превʼю — `AdwActionRow:body` (GNOME 52) |
| Профіль співрозмовника | AdwOverlaySplitView (sidebar справа) |
| Нова група | AdwDialog |
| Вхід | AdwNavigationView: QR → номер → код |
| Анімації | AdwSpringAnimation / AdwTimedAnimation, з повагою до «Зменшити рух» |
| Іконки | власні SVG через GtkSvg (контур / заливка як стани) |

## Токени → CSS

`tokens.json` перетворюється на `@define-color`/CSS-змінні в `style.css` застосунку. Акцентні теми (blue / teal / purple / pink / orange) з макетів — це набори `--acc`, `--acc2`, `--accfg`, `--wp1`, `--wp2`, задані в `renderVals()` у `mockups/Main.dc.html`. За замовчуванням береться системний акцент з AdwStyleManager.

## Не входить

Логіка (TDLib), бекенд, локалізація, реальні фото.

## Посилання на картинки в макетах

У `*.dc.html` картинки підключені як `/_blob/<id>`, а локально це файли з `assets/`:
- `/_blob/e7ccbb27b946e6f6524d0c1212ec4414` → `assets/sea.jpg`
- `/_blob/41f510a70ca75b43eaaed0a389252487` → `assets/lake.jpg`
- `/_blob/d4029204898e904de698c9979eecff9b` → `assets/pattern.svg`
- `/_blob/b9fca8464d92488059ba4681d2c6c184` → `assets/tg-placeholder.png`
