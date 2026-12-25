import { activity, keyboard, language, ready, settings, storage } from '/__sdk/index.js';

/** Keeps the stored list well under the 64 KB limit of one storage value. */
const MAX_TASKS = 200;

/** The widget's own texts by language; the manifest translates its name and settings. */
const TEXTS = {
  en: {
    title: 'To-do',
    add: 'Add a task',
    left: (count) => `${count} left`,
    clear: 'Clear done',
    empty: 'Nothing to do',
    allDone: 'All done',
    markDone: 'Mark as done',
    markNotDone: 'Mark as not done',
    remove: 'Delete',
    full: `At most ${MAX_TASKS} tasks`,
  },
  de: {
    title: 'Aufgaben',
    add: 'Neue Aufgabe',
    left: (count) => `${count} offen`,
    clear: 'Erledigte löschen',
    empty: 'Nichts zu tun',
    allDone: 'Alles erledigt',
    markDone: 'Als erledigt markieren',
    markNotDone: 'Als offen markieren',
    remove: 'Löschen',
    full: `Höchstens ${MAX_TASKS} Aufgaben`,
  },
  es: {
    title: 'Tareas',
    add: 'Agregar tarea',
    left: (count) => `Por hacer: ${count}`,
    clear: 'Borrar hechas',
    empty: 'Nada por hacer',
    allDone: 'Todo hecho',
    markDone: 'Marcar como hecha',
    markNotDone: 'Marcar como pendiente',
    remove: 'Eliminar',
    full: `Máximo ${MAX_TASKS} tareas`,
  },
  fr: {
    title: 'Tâches',
    add: 'Ajouter une tâche',
    left: (count) => `${count} à faire`,
    clear: 'Effacer les terminées',
    empty: 'Rien à faire',
    allDone: 'Tout est fait',
    markDone: 'Marquer comme terminée',
    markNotDone: 'Marquer comme non terminée',
    remove: 'Supprimer',
    full: `${MAX_TASKS} tâches au maximum`,
  },
  it: {
    title: 'Attività',
    add: 'Aggiungi un’attività',
    left: (count) => `${count} da fare`,
    clear: 'Elimina completate',
    empty: 'Niente da fare',
    allDone: 'Tutto fatto',
    markDone: 'Segna come completata',
    markNotDone: 'Segna come non completata',
    remove: 'Elimina',
    full: `Al massimo ${MAX_TASKS} attività`,
  },
  ja: {
    title: 'ToDo',
    add: 'タスクを追加',
    left: (count) => `残り${count}件`,
    clear: '完了分を消去',
    empty: 'やることはありません',
    allDone: 'すべて完了',
    markDone: '完了にする',
    markNotDone: '未完了に戻す',
    remove: '削除',
    full: `タスクは${MAX_TASKS}件まで`,
  },
  ko: {
    title: '할 일',
    add: '할 일 추가',
    left: (count) => `${count}개 남음`,
    clear: '완료 항목 지우기',
    empty: '할 일이 없어요',
    allDone: '모두 끝냈어요',
    markDone: '완료로 표시',
    markNotDone: '완료 표시 해제',
    remove: '삭제',
    full: `할 일은 최대 ${MAX_TASKS}개예요`,
  },
  pl: {
    title: 'Do zrobienia',
    add: 'Dodaj zadanie',
    left: (count) => `Zostało: ${count}`,
    clear: 'Usuń ukończone',
    empty: 'Nic do zrobienia',
    allDone: 'Wszystko zrobione',
    markDone: 'Oznacz jako ukończone',
    markNotDone: 'Oznacz jako nieukończone',
    remove: 'Usuń',
    full: `Limit zadań: ${MAX_TASKS}`,
  },
  pt: {
    title: 'Tarefas',
    add: 'Adicionar tarefa',
    left: (count) => `A fazer: ${count}`,
    clear: 'Limpar feitas',
    empty: 'Nada a fazer',
    allDone: 'Tudo feito',
    markDone: 'Marcar como feita',
    markNotDone: 'Marcar como pendente',
    remove: 'Excluir',
    full: `Máximo de ${MAX_TASKS} tarefas`,
  },
  ru: {
    title: 'Задачи',
    add: 'Добавить задачу',
    left: (count) => `осталось ${count}`,
    clear: 'Убрать готовые',
    empty: 'Дел нет',
    allDone: 'Всё сделано',
    markDone: 'Отметить как сделанную',
    markNotDone: 'Отметить как несделанную',
    remove: 'Удалить',
    full: `Не больше ${MAX_TASKS} задач`,
  },
  tr: {
    title: 'Yapılacaklar',
    add: 'Görev ekle',
    left: (count) => `${count} kaldı`,
    clear: 'Bitenleri sil',
    empty: 'Yapılacak bir şey yok',
    allDone: 'Hepsi bitti',
    markDone: 'Bitti olarak işaretle',
    markNotDone: 'Bitmedi olarak işaretle',
    remove: 'Sil',
    full: `En fazla ${MAX_TASKS} görev`,
  },
  uk: {
    title: 'Справи',
    add: 'Додати справу',
    left: (count) => `Лишилося: ${count}`,
    clear: 'Прибрати виконані',
    empty: 'Справ немає',
    allDone: 'Усе зроблено',
    markDone: 'Позначити виконаною',
    markNotDone: 'Позначити невиконаною',
    remove: 'Видалити',
    full: `Не більше ніж ${MAX_TASKS} справ`,
  },
  zh: {
    title: '待办',
    add: '添加任务',
    left: (count) => `还剩 ${count} 个`,
    clear: '清除已完成',
    empty: '没有待办任务',
    allDone: '全部完成',
    markDone: '标记为已完成',
    markNotDone: '标记为未完成',
    remove: '删除',
    full: `最多 ${MAX_TASKS} 个任务`,
  },
};

/** Texts in Lizun's language, or in English for a language the widget does not know. */
let text = TEXTS.en;

const title = document.getElementById('title');
const input = document.getElementById('add');
const list = document.getElementById('list');
const left = document.getElementById('left');
const clear = document.getElementById('clear');
const empty = document.getElementById('empty');

/** @type {{ text: string, done: boolean }[]} */
let tasks = [];
let options;
/** Color for secondary text, from the island theme. */
let secondary;

function save() {
  storage.set('tasks', tasks).catch((error) => console.warn('could not save the tasks', error));
}

/** Tasks in display order, as the settings ask. */
function visibleTasks() {
  if (options.completed === 'hidden') return tasks.filter((task) => !task.done);
  if (options.completed === 'bottom') return [...tasks.filter((t) => !t.done), ...tasks.filter((t) => t.done)];
  return tasks;
}

/** What the closed island shows, to skip sending the same activity again. */
let shownActivity;

/** The next open task in the closed island, and how many more are left. */
function showActivity() {
  const open = tasks.filter((task) => !task.done);
  const next =
    options.showInIsland && open.length
      ? {
          leading: { icon: 'list-checks' },
          title: open[0].text.slice(0, 100),
          trailing: open.length > 1 ? { text: `+${open.length - 1}`, color: secondary } : undefined,
        }
      : null;
  const key = JSON.stringify(next);
  if (key === shownActivity) return;
  shownActivity = key;
  const update = next ? activity.set(next) : activity.clear();
  update.catch((error) => console.warn('could not update the live activity', error));
}

function render() {
  showActivity();
  const open = tasks.filter((task) => !task.done).length;
  const done = tasks.length - open;
  title.textContent = text.title;
  clear.textContent = text.clear;
  input.placeholder = tasks.length >= MAX_TASKS ? text.full : text.add;
  left.textContent = tasks.length ? text.left(open) : '';
  clear.hidden = done === 0;

  const shown = visibleTasks();
  empty.hidden = shown.length > 0;
  empty.textContent = done && !open ? text.allDone : text.empty;
  list.replaceChildren(
    ...shown.map((task) => {
      const item = document.createElement('li');
      item.className = task.done ? 'task done' : 'task';

      const check = document.createElement('button');
      check.className = 'check';
      check.title = task.done ? text.markNotDone : text.markDone;
      check.textContent = task.done ? '✓' : '';
      check.addEventListener('click', () => {
        task.done = !task.done;
        save();
        render();
        if (task.done) activity.celebrate().catch((error) => console.warn('could not celebrate', error));
      });

      const label = document.createElement('span');
      label.className = 'text';
      label.textContent = task.text;
      label.title = task.text;

      const remove = document.createElement('button');
      remove.className = 'remove';
      remove.title = text.remove;
      remove.textContent = '×';
      remove.addEventListener('click', () => {
        tasks = tasks.filter((t) => t !== task);
        save();
        render();
      });

      item.append(check, label, remove);
      return item;
    }),
  );
}

// Enter adds the task and keeps the field ready for the next one; Enter in an empty field, or
// Esc, hands the keyboard back to the app you were working in.
input.addEventListener('keydown', (event) => {
  if (event.key !== 'Enter') return;
  const value = input.value.trim();
  if (!value) {
    keyboard.release();
    return;
  }
  if (tasks.length >= MAX_TASKS) {
    input.value = '';
    input.placeholder = text.full;
    return;
  }
  const task = { text: value, done: false };
  tasks = options.newOnTop ? [task, ...tasks] : [...tasks, task];
  input.value = '';
  save();
  render();
});

clear.addEventListener('click', () => {
  tasks = tasks.filter((task) => !task.done);
  save();
  render();
});

const context = await ready();
text = TEXTS[context.language] ?? TEXTS.en;
language.subscribe((next) => {
  text = TEXTS[next] ?? TEXTS.en;
  render();
});
options = context.settings;
secondary = context.theme.textSecondary;
settings.subscribe((next) => {
  options = next;
  render();
});
const stored = await storage.get('tasks');
tasks = Array.isArray(stored) ? stored : [];
render();
