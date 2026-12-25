//! The thread a model works on: read into memory at its first use, asked one thing after another, and let
//! go when nobody asked it anything for a while. The page never waits for it: it asks, and looks each
//! time whether an answer came.
//!
//! ```text
//!   idle ──first use, or picked──► loading ──► loaded ──2 minutes with nothing asked──► idle
//!                                     └── cannot be read ──► failed, and the next use tries again
//! ```
//!
//! Stop is at once for the person: what was asked for is not wanted any more, so its answer is dropped and
//! what still waits is passed over. (A sentence that is being made is made to its end, unheard: at most a
//! second or so.)

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use dry_core::models::{Model, Runs};
use dry_core::voice::{Live, Made, Say, Sound, Why, Worker};

use super::kept;
use crate::host;

/// How long it stays in memory with nothing to do.
const IDLE: Duration = Duration::from_secs(120);

#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    /// Not in memory.
    Idle,
    Loading,
    Loaded,
    Failed(String),
}

/// How one is made, on its own thread.
pub type Makes = Arc<dyn Fn() -> Result<Worker, Why> + Send + Sync>;

enum Order {
    Prepare,
    Hear { number: usize, phrase: Sound, language: String },
    Live { number: usize, ask: LiveAsk },
    Say { number: usize, what: Say },
    LetGo,
}

/// What one that hears while something is said is asked.
enum LiveAsk {
    Begin { language: String, options: Vec<(String, String)> },
    More(Sound),
    End,
}

/// Which orders are still wanted, and where their answers go.
struct Asker {
    wanted: Arc<[AtomicUsize; 2]>,
    answers: Sender<(usize, Answer)>,
}

enum Answer {
    Words(Result<String, Why>),
    Live(Result<Live, Why>),
    Sound(Result<Made, Why>),
}

impl Asker {
    fn wants(&self, number: usize) -> bool {
        self.wanted.iter().any(|wanted| wanted.load(Ordering::Relaxed) == number)
    }
}

/// A thread for one model. It ends when the last that can ask it is gone.
#[derive(Clone)]
pub struct Thread {
    orders: Sender<(Option<Arc<Asker>>, Order)>,
    stage: Arc<Mutex<Stage>>,
    /// Orders not done yet.
    waits: Arc<AtomicUsize>,
}

impl Thread {
    pub fn new(makes: Makes, idle: Duration) -> Thread {
        let (orders, taken) = channel();
        let thread = Thread { orders, stage: Arc::new(Mutex::new(Stage::Idle)), waits: Arc::default() };
        let (stage, waits) = (thread.stage.clone(), thread.waits.clone());
        let spawned = std::thread::Builder::new().name("model".into()).spawn(move || works(&taken, &makes, idle, &stage, &waits));
        if let Err(why) = spawned {
            *locked(&thread.stage) = Stage::Failed(why.to_string());
        }
        thread
    }

    pub fn stage(&self) -> Stage {
        locked(&self.stage).clone()
    }

    fn order(&self, asker: Option<&Arc<Asker>>, order: Order) {
        // Seen as loading from this moment: who asks next must not think that it is idle.
        let mut stage = locked(&self.stage);
        if !matches!(*stage, Stage::Loaded) && !matches!(order, Order::LetGo) {
            *stage = Stage::Loading;
        }
        self.waits.fetch_add(1, Ordering::Relaxed);
        if self.orders.send((asker.cloned(), order)).is_err() {
            self.waits.fetch_sub(1, Ordering::Relaxed);
            *stage = Stage::Failed("its thread ended".into());
        }
    }
}

fn locked<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

fn works(orders: &Receiver<(Option<Arc<Asker>>, Order)>, makes: &Makes, idle: Duration, stage: &Mutex<Stage>, waits: &AtomicUsize) {
    let mut worker: Option<Worker> = None;
    loop {
        let next = match &worker {
            Some(_) => orders.recv_timeout(idle),
            None => orders.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let (asker, order) = match next {
            Ok(next) => next,
            Err(RecvTimeoutError::Timeout) => {
                // (Under the lock: one who orders now either finds it idle, or is waited for.)
                let mut stage = locked(stage);
                if waits.load(Ordering::Relaxed) == 0 {
                    (worker, *stage) = (None, Stage::Idle);
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => return,
        };
        does(asker.as_deref(), order, &mut worker, makes, stage);
        waits.fetch_sub(1, Ordering::Relaxed);
    }
}

fn does(asker: Option<&Asker>, order: Order, worker: &mut Option<Worker>, makes: &Makes, stage: &Mutex<Stage>) {
    if matches!(order, Order::LetGo) {
        *worker = None;
        *locked(stage) = Stage::Idle;
        return;
    }
    let is_wanted = |number: usize| asker.is_some_and(|asker| asker.wants(number));
    if worker.is_none() {
        match makes() {
            Ok(made) => {
                *worker = Some(made);
                *locked(stage) = Stage::Loaded;
            }
            Err(why) => {
                *locked(stage) = Stage::Failed(why.said(&dry_core::ui::LANGUAGES[0]).trim_end_matches('.').to_string());
                return answer(asker, &order, Err(why));
            }
        }
    }
    let (Some(asker), Some(worker)) = (asker, worker) else { return };
    // (Nobody waits any more when the page is gone.)
    let tell = |number: usize, answer: Answer| asker.answers.send((number, answer)).is_ok();
    match (order, worker) {
        (Order::Hear { number, phrase, language }, Worker::Hears(hears)) if is_wanted(number) => {
            tell(number, Answer::Words(hears.hear(&phrase, &language)));
        }
        (Order::Live { number, ask }, Worker::HearsLive(hears)) if is_wanted(number) => {
            let came = match ask {
                LiveAsk::Begin { language, options } => hears.begin(&language, &options).map(|()| Vec::new()),
                LiveAsk::More(sound) => hears.more(&sound),
                LiveAsk::End => hears.end().map(|mut came| {
                    came.push(Live::Over);
                    came
                }),
            };
            match came {
                Ok(came) => {
                    for one in came {
                        tell(number, Answer::Live(Ok(one)));
                    }
                }
                Err(why) => {
                    tell(number, Answer::Live(Err(why)));
                }
            }
        }
        (Order::Say { number, what }, Worker::Speaks(speaks)) if is_wanted(number) => {
            let said = speaks.say(&what, &mut |sound| tell(number, Answer::Sound(Ok(Made::Sound(sound)))) && is_wanted(number));
            tell(number, Answer::Sound(said.map(|()| Made::All)));
        }
        _ => {}
    }
}

/// What was asked for cannot be done.
fn answer(asker: Option<&Asker>, order: &Order, why: Result<(), Why>) {
    let (Some(asker), Err(why)) = (asker, why) else { return };
    let given = match order {
        Order::Hear { number, .. } => (*number, Answer::Words(Err(why))),
        Order::Live { number, .. } => (*number, Answer::Live(Err(why))),
        Order::Say { number, .. } => (*number, Answer::Sound(Err(why))),
        Order::Prepare | Order::LetGo => return,
    };
    let _ = asker.answers.send(given);
}

// ── One thread for each model ────────────────────────────────────────────

/// By the state's folder and the model; with what it was made from, so that a file that was changed, or a
/// parameter of a server's, makes another.
type Threads = BTreeMap<(PathBuf, String), (String, Thread)>;
static THREADS: Mutex<Threads> = Mutex::new(BTreeMap::new());

/// The thread of a model: `values` are what the person set of it, which a server is given.
pub fn thread(state: &Path, model: &Model, values: &[(String, String)]) -> Thread {
    let given = if model.runs == Runs::Server { values.to_vec() } else { Vec::new() };
    let made_from = format!("{model:?} {given:?}");
    let mut threads = locked(&THREADS);
    let key = (state.to_path_buf(), model.id.clone());
    if let Some((from, thread)) = threads.get(&key)
        && *from == made_from
    {
        return thread.clone();
    }
    let (state, model) = (state.to_path_buf(), model.clone());
    let makes: Makes = Arc::new(move || match model.runs {
        Runs::Server => host::ask_server(&model, &given),
        Runs::Plug => host::start_plug(&model),
        _ if model.files.iter().all(|file| kept::is_kept(&state, file)) => host::load_model(&model.shape, &kept::parts(&state, &model)),
        _ => Err(Why::NotFetched(model.name.clone())),
    });
    let thread = Thread::new(makes, IDLE);
    threads.insert(key, (made_from, thread.clone()));
    thread
}

/// Where a model is, without beginning anything.
pub fn stage(state: &Path, id: &str) -> Stage {
    locked(&THREADS).get(&(state.to_path_buf(), id.to_string())).map_or(Stage::Idle, |(_, thread)| thread.stage())
}

/// Read a model into memory now, beside whatever else goes on.
pub fn prepare(state: &Path, model: &Model) {
    thread(state, model, &[]).order(None, Order::Prepare);
}

/// Take it out of memory, for its files to go. Refused while it works.
pub fn let_go(state: &Path, id: &str) -> Result<(), String> {
    let found = locked(&THREADS).get(&(state.to_path_buf(), id.to_string())).map(|(_, thread)| thread.clone());
    match found {
        Some(thread) if thread.waits.load(Ordering::Relaxed) > 0 => Err(format!("{id}: it works right now; try again when it is done")),
        Some(thread) => {
            thread.order(None, Order::LetGo);
            Ok(())
        }
        None => Ok(()),
    }
}

// ── What the senses ask ──────────────────────────────────────────────────

/// One that asks a thread, and what came of it.
struct Asks {
    asker: Arc<Asker>,
    came: Receiver<(usize, Answer)>,
    last: usize,
}

/// Numbers from 1, so that 0 is none.
impl Asks {
    fn new() -> Asks {
        let (answers, came) = channel();
        Asks { asker: Arc::new(Asker { wanted: Arc::default(), answers }), came, last: 0 }
    }

    /// The next order's number; from now on `at` wants it alone.
    fn next(&mut self, at: usize) -> usize {
        self.last += 1;
        self.asker.wanted[at].store(self.last, Ordering::Relaxed);
        self.last
    }

    fn forget(&self) {
        self.asker.wanted.iter().for_each(|wanted| wanted.store(0, Ordering::Relaxed));
    }
}

/// Has phrases heard by a thread: those of one listening are wanted together, so they share a number.
pub struct ThreadHears(Asks);

impl ThreadHears {
    pub fn new() -> ThreadHears {
        let mut asks = Asks::new();
        asks.next(0);
        ThreadHears(asks)
    }

    pub fn hear(&mut self, thread: &Thread, phrase: Sound, language: &str) {
        thread.order(Some(&self.0.asker), Order::Hear { number: self.0.last, phrase, language: language.to_string() });
    }

    pub fn heard(&mut self) -> Vec<Result<String, Why>> {
        let number = self.0.last;
        self.0.came.try_iter().filter_map(|(of, answer)| if let Answer::Words(words) = answer { (of == number).then_some(words) } else { None }).collect()
    }

    pub fn forget(&mut self) {
        self.0.next(0);
    }
}

/// Has what is said heard by a thread as it comes. All that belongs to one listening shares a number.
pub struct ThreadHearsLive(Asks);

impl ThreadHearsLive {
    pub fn new() -> ThreadHearsLive {
        ThreadHearsLive(ThreadHears::new().0)
    }

    fn order(&self, thread: &Thread, ask: LiveAsk) {
        thread.order(Some(&self.0.asker), Order::Live { number: self.0.last, ask });
    }

    pub fn begin(&mut self, thread: &Thread, language: &str, options: Vec<(String, String)>) {
        self.order(thread, LiveAsk::Begin { language: language.to_string(), options });
    }

    pub fn more(&mut self, thread: &Thread, sound: Sound) {
        self.order(thread, LiveAsk::More(sound));
    }

    pub fn end(&mut self, thread: &Thread) {
        self.order(thread, LiveAsk::End);
    }

    pub fn came(&mut self) -> Vec<Result<Live, Why>> {
        let number = self.0.last;
        self.0.came.try_iter().filter_map(|(of, answer)| if let Answer::Live(live) = answer { (of == number).then_some(live) } else { None }).collect()
    }

    pub fn forget(&mut self) {
        self.0.next(0);
    }
}

/// Has sentences said by a thread, the next one while this one is heard.
pub struct ThreadSays {
    asks: Asks,
    now: usize,
    ahead: Option<(usize, Say)>,
    /// In the order they were made.
    made: Vec<(usize, Result<Made, Why>)>,
}

impl ThreadSays {
    pub fn new() -> ThreadSays {
        ThreadSays { asks: Asks::new(), now: 0, ahead: None, made: Vec::new() }
    }

    pub fn say(&mut self, thread: &Thread, what: &Say) {
        self.now = match self.ahead.take() {
            Some((number, ahead)) if ahead == *what => {
                self.asks.asker.wanted[0].store(number, Ordering::Relaxed);
                number
            }
            _ => self.order(thread, 0, what),
        };
        self.made.retain(|(number, _)| *number == self.now);
    }

    /// (What was expected before and never said stays among the made until the next `say`.)
    pub fn expect(&mut self, thread: &Thread, what: &Say) {
        let number = self.order(thread, 1, what);
        self.ahead = Some((number, what.clone()));
    }

    fn order(&mut self, thread: &Thread, at: usize, what: &Say) -> usize {
        let number = self.asks.next(at);
        thread.order(Some(&self.asks.asker), Order::Say { number, what: what.clone() });
        number
    }

    pub fn made(&mut self) -> Option<Result<Made, Why>> {
        self.made.extend(self.asks.came.try_iter().filter_map(|(number, answer)| if let Answer::Sound(sound) = answer { Some((number, sound)) } else { None }));
        let at = self.made.iter().position(|(number, _)| *number == self.now)?;
        Some(self.made.remove(at).1)
    }

    pub fn forget(&mut self) {
        self.asks.forget();
        (self.now, self.ahead) = (0, None);
        self.made.clear();
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use dry_core::voice::{Hear, Speak};

    use super::*;

    /// Hears a phrase as how long it lasts, and says words as so many samples; counts how often it was read.
    struct Slow(Duration);
    impl Hear for Slow {
        fn hear(&mut self, phrase: &Sound, _: &str) -> Result<String, Why> {
            std::thread::sleep(self.0);
            Ok(phrase.samples.len().to_string())
        }
    }
    impl Speak for Slow {
        fn say(&mut self, what: &Say, give: &mut dyn FnMut(Sound) -> bool) -> Result<(), Why> {
            std::thread::sleep(self.0);
            give(Sound { samples: vec![0.; what.words.len()], rate: 1 });
            Ok(())
        }
    }

    fn waited<T>(mut look: impl FnMut() -> Option<T>) -> T {
        for _ in 0..500 {
            if let Some(found) = look() {
                return found;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("it never came");
    }

    /// How many samples there are in the next piece of what is said.
    fn long(made: Option<Result<Made, Why>>) -> Option<usize> {
        made.map(|made| if let Ok(Made::Sound(sound)) = made { sound.samples.len() } else { panic!("{made:?}") })
    }

    fn phrase(long: usize) -> Sound {
        Sound { samples: vec![0.; long], rate: 1 }
    }

    fn say(words: &str) -> Say {
        Say { words: words.into(), language: "en-US".into(), voice: None, speed: 1., options: Vec::new() }
    }

    #[test]
    fn it_is_read_at_its_first_use_let_go_when_idle_and_read_again() {
        let reads = Arc::new(AtomicUsize::new(0));
        let counted = reads.clone();
        let makes: Makes = Arc::new(move || {
            counted.fetch_add(1, Ordering::Relaxed);
            Ok(Worker::Hears(Box::new(Slow(Duration::ZERO))))
        });
        let thread = Thread::new(makes, Duration::from_millis(60));
        assert_eq!((thread.stage(), reads.load(Ordering::Relaxed)), (Stage::Idle, 0), "nothing is read before it is asked");
        let mut hears = ThreadHears::new();
        for turn in 1..=2 {
            hears.hear(&thread, phrase(7), "en-US");
            assert_eq!(waited(|| hears.heard().pop()), Ok("7".into()));
            assert_eq!(reads.load(Ordering::Relaxed), turn);
            waited(|| (thread.stage() == Stage::Idle).then_some(()));
        }
    }

    #[test]
    fn what_was_stopped_never_comes_and_what_waited_is_passed_over() {
        let thread = Thread::new(Arc::new(|| Ok(Worker::Hears(Box::new(Slow(Duration::from_millis(40)))))), IDLE);
        let mut hears = ThreadHears::new();
        (0..20).for_each(|_| hears.hear(&thread, phrase(1), "en-US"));
        hears.forget();
        hears.hear(&thread, phrase(9), "en-US");
        let began = std::time::Instant::now();
        assert_eq!(waited(|| hears.heard().pop()), Ok("9".into()));
        assert!(began.elapsed() < Duration::from_millis(400), "the twenty before it were not all heard: {:?}", began.elapsed());
    }

    #[test]
    fn the_next_sentence_is_made_ahead_and_a_failure_says_why() {
        let thread = Thread::new(Arc::new(|| Ok(Worker::Speaks(Box::new(Slow(Duration::from_millis(20)))))), IDLE);
        let mut says = ThreadSays::new();
        says.say(&thread, &say("one"));
        says.expect(&thread, &say("three"));
        assert_eq!(waited(|| long(says.made())), 3);
        assert_eq!(waited(|| says.made()), Ok(Made::All));
        // It is made while nobody asks for it: nothing of the first is left to come.
        waited(|| {
            assert!(says.made().is_none());
            (!says.made.is_empty()).then_some(())
        });
        says.say(&thread, &say("three"));
        assert_eq!(long(says.made()), Some(5), "it was there already");
        says.say(&thread, &say("four"));
        says.forget();
        std::thread::sleep(Duration::from_millis(60));
        assert!(says.made().is_none());

        let broken = Thread::new(Arc::new(|| Err(Why::Failed("no such file".into()))), IDLE);
        let mut says = ThreadSays::new();
        says.say(&broken, &say("one"));
        assert_eq!(waited(|| says.made()), Err(Why::Failed("no such file".into())));
        assert_eq!(broken.stage(), Stage::Failed("It stopped: no such file".into()));
    }
}
