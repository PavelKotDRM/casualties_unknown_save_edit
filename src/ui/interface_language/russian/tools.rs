pub(super) fn translate(source: &str) -> Option<&'static str> {
    match source {
        "Changes and comparison" => Some("Изменения и сравнение"),
        "Save diagnostics" => Some("Проверка сохранения"),
        "Character presets" => Some("Наборы персонажа"),
        "Crafting planner" => Some("Планировщик крафта"),
        "Check for updates" => Some("Проверка обновлений"),
        "Available now" => Some("Можно изготовить"),
        "Character ID" => Some("ID персонажа"),
        "Check GitHub for a stable release. Saves and settings stay on this computer." => Some(
            "Поиск стабильной версии на GitHub. Сохранения и настройки остаются на компьютере.",
        ),
        "Check now" => Some("Проверить сейчас"),
        "Choose a save version" => Some("Выберите версию сохранения"),
        "Clear selection" => Some("Снять выделение"),
        "Compare all fields" => Some("Сравнить все поля"),
        "Compare with file…" => Some("Сравнить с файлом…"),
        "Confirm delete" => Some("Подтвердить удаление"),
        "Drag to another slot" => Some("Перетащите в другой слот"),
        "Duplicate disk version" => Some("Дублировать версию с диска"),
        "Edit a separate copy…" => Some("Редактировать отдельную копию…"),
        "Equipment and contents" => Some("Экипировка и содержимое"),
        "Favourites only" => Some("Только избранное"),
        "Health and limbs" => Some("Здоровье и конечности"),
        "Load disk version and discard edits" => Some("Загрузить с диска и отбросить правки"),
        "Missing ingredients first" => Some("Сначала недостающие"),
        "No differences" => Some("Различий нет"),
        "No issues found" => Some("Проблем не найдено"),
        "No matches" => Some("Ничего не найдено"),
        "No newer release" => Some("Новых версий нет"),
        "Open release page" => Some("Открыть страницу релиза"),
        "Original" => Some("Исходное значение"),
        "Overwrite with my version" => Some("Перезаписать моей версией"),
        "Preset name" => Some("Название набора"),
        "Read-only backup" => Some("Резервная копия открыта для чтения"),
        "Reading game data…" => Some("Загрузка данных игры…"),
        "Recreate slot" => Some("Восстановить слот"),
        "Rename slot" => Some("Переименовать слот"),
        "Repair selected" => Some("Починить выбранные"),
        "Revert field" => Some("Отменить правку"),
        "Save preset" => Some("Сохранить набор"),
        "Save selected sections locally. Applying a preset replaces those sections and can be undone." => {
            Some(
                "Сохраните выбранные разделы на компьютере. Набор заменит их значения. Это действие можно отменить.",
            )
        }
        "Search fields or values" => Some("Поиск по полям и значениям"),
        "Search inventory" => Some("Поиск в инвентаре"),
        "Search recipes" => Some("Поиск рецептов"),
        "Search slots" => Some("Поиск слотов"),
        "Select visible" => Some("Выбрать видимые"),
        "Since last save" => Some("С последнего сохранения"),
        "Slot duplicated" => Some("Создана копия слота"),
        "Slot name" => Some("Название слота"),
        "Structural edits to inventory and limbs are reverted with their components." => Some(
            "Изменения состава инвентаря и конечностей отменяются вместе со связанными компонентами.",
        ),
        "The display name stays in the editor. The game filename and backups stay linked." => {
            Some("Название видно в редакторе. Имя файла и связь с резервными копиями сохранятся.")
        }
        "The file changed on disk. Overwriting it will back up the disk version." => Some(
            "Файл изменился на диске. Перед перезаписью редактор сохранит его резервную копию.",
        ),
        "The file changed on disk. Save to choose which version to keep." => {
            Some("Файл изменился на диске. Нажмите «Сохранить», чтобы выбрать версию.")
        }
        "This slot is missing. Saving here will recreate it." => {
            Some("Файл слота исчез с диска. При сохранении он будет создан заново.")
        }
        "This name is in use" => Some("Это название уже занято"),
        "Update available" => Some("Доступно обновление"),
        "Update check failed" => Some("Не удалось проверить обновления"),
        "Uses the current inventory, including unsaved edits. Favourites and items on the ground are excluded." => {
            Some(
                "Расчёт учитывает несохранённые изменения инвентаря. Избранные предметы и предметы на земле исключены.",
            )
        }
        "no" => Some("нет"),
        "Missing ingredients" => Some("Не хватает ингредиентов"),
        "Available with risk" => Some("Можно изготовить с риском"),
        "Recipe hidden by INT" => Some("Не хватает интеллекта для отображения"),
        "Unfavourite" => Some("Убрать из избранного"),
        "Newest first" => Some("Сначала новые"),
        "Oldest first" => Some("Сначала старые"),
        "Expected an integer" => Some("Ожидается целое число"),
        "Expected a number" => Some("Ожидается число"),
        "Expected a boolean" => Some("Ожидается логическое значение"),
        "Index outside installed game data" => {
            Some("Индекс отсутствует в данных установленной игры")
        }
        "Missing game field" => Some("Отсутствует поле игры"),
        "Limb count differs from the game" => Some("Число конечностей отличается от данных игры"),
        "Expected an object" => Some("Ожидается объект"),
        "Unknown item in this installation" => Some("Предмет отсутствует в установленной игре"),
        "Missing item ID" => Some("Нет идентификатора предмета"),
        "Condition outside 0–100%" => Some("Состояние за пределами 0–100%"),
        "Invalid setting" => Some("Неверный параметр"),
        "Duplicate setting" => Some("Параметр повторяется"),
        "Missing setting value" => Some("Нет значения параметра"),
        "Check setting type or range" => Some("Проверьте тип или диапазон параметра"),
        "Missing settings" => Some("Не хватает настроек"),
        "Expected an array" => Some("Ожидается массив"),
        "Missing recipes" => Some("Не хватает рецептов"),
        "Invalid recipe entry" => Some("Неверная запись рецепта"),
        "Add defaults" => Some("Добавить из игры"),
        "Clamp to 0–100%" => Some("Ограничить до 0–100%"),
        "Remove duplicate" => Some("Убрать повтор"),
        "Select at least one available section" => Some("Выберите хотя бы один доступный раздел"),
        "Missing body" => Some("Нет данных тела"),
        "Missing skills" => Some("Нет данных навыков"),
        "Invalid preset" => Some("Некорректный набор"),
        "Incompatible limb count" => Some("Несовместимое количество конечностей"),
        _ => None,
    }
}
