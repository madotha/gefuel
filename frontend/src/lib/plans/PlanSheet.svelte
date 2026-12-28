<script lang="ts">
	import { tick, untrack } from 'svelte';
	import { beforeNavigate, goto, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import {
		api,
		failureOf,
		redirectFor,
		type CreateCost,
		type Failure,
		type Me,
		type Plan,
		type Vehicle
	} from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { localDate } from '#lib/dashboard/view.ts';
	import { UNDO_MS } from '#lib/history/remove.ts';
	import { hold } from '#lib/leave.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { pushState } from '#lib/step.ts';
	import { openAdd } from '#lib/stops/adding.svelte.ts';
	import { toast } from '#lib/toast.svelte.ts';
	import { Button, desktop, Notice, Sheet } from '#lib/ui/index.ts';
	import { onlyReads } from '#lib/vehicles/access.ts';
	import { canLog, isArchived } from '#lib/vehicles/vehicles.ts';
	import { isGone, planFailure } from './answers.ts';
	import { doneWithout, offerPlan, plansChanged, sayDone } from './done.ts';
	import Later from './Later.svelte';
	import { planOpener, type PlanStep } from './open.svelte.ts';
	import PlanDetails from './PlanDetails.svelte';
	import PlanEditor from './PlanEditor.svelte';
	import { planList } from './plans.svelte.ts';
	import { planTitle } from './plans.ts';
	import { dayText } from './texts.ts';

	/**
	 * A plan in a sheet over whatever page is shown: to look at, to do, to put off, to edit and to delete. What changes it closes the
	 * sheet and says so in a message, most of them with a way back.
	 */
	interface Props {
		me: Me;
		vehicles: Vehicle[] | null;
	}

	let { me, vehicles }: Props = $props();

	const step = $derived(page.state.plan);
	/** Stays while the sheet leaves. */
	let last = $state.raw<PlanStep | null>(null);
	$effect.pre(() => {
		if (step) last = step;
	});
	const shown = $derived(step ?? last);
	const vehicle = $derived(vehicles?.find(({ id }) => id === shown?.vehicle) ?? null);
	const writable = $derived(canLog(vehicle));
	const looking = $derived(step?.view === 'show' || step?.view === 'later');

	// ---- The plan: what the list knows at once, then as it is now ----

	let plan = $state.raw<Plan | null>(null);
	let failure = $state.raw<Failure | null>(null);
	let run = 0;

	async function load(on: string, id: string) {
		const mine = (run += 1);
		failure = null;
		try {
			const found = await api.plan(on, id);
			if (mine === run) plan = found;
		} catch (caught) {
			if (mine !== run) return;
			failure = failureOf(caught);
			if (isGone(failure)) plan = null;
			const target = redirectFor(failure);
			if (target) await goto(resolve(target), { invalidateAll: true });
		}
	}

	const wanted = $derived(step?.id ?? null);
	$effect(() => {
		const [on, id] = [step?.vehicle, wanted];
		if (on === undefined || id === null) return;
		untrack(() => {
			if (plan?.id !== id) plan = planList.of(on)?.find((other) => other.id === id) ?? null;
			message = '';
			void load(on, id);
		});
		return () => {
			run += 1;
		};
	});
	/** For the kilometres that are left. The list has it for the vehicle that is shown. */
	const odometer = $derived(shown ? planList.odometer(shown.vehicle) : null);

	// ---- Closing: every view is a step in the browser's history ----

	/** The form is closed on purpose: nothing asks any more. */
	let closing = false;

	/** How many steps of this sheet lie on top of the page. */
	function depth(): number {
		if (!step) return 0;
		const question = page.state.discardPlan === true ? 1 : 0;
		if (step.view === 'form') return step.below + 1 + question;
		return step.view === 'later' ? 2 : 1;
	}

	function back(steps: number): Promise<void> {
		if (steps === 0) return Promise.resolve();
		return new Promise<void>((done) => {
			addEventListener('popstate', () => setTimeout(done), { once: true });
			history.go(-steps);
		}).then(tick);
	}

	/** Resolves when the page alone is there again. */
	async function closeAll(): Promise<void> {
		closing = true;
		await back(depth());
		closing = false;
	}

	let leaving = false;
	/** One step back; Escape and a tap at the same time are one. */
	async function dismiss() {
		if (leaving || !step) return;
		if (step.view === 'form' && editor?.edited()) {
			ask(null);
			return;
		}
		leaving = true;
		closing = true;
		await back(1);
		closing = leaving = false;
	}

	// ---- The form ----

	let editor = $state<PlanEditor>();
	/** The open form. It stays until the state of the page and what is typed agree that it goes. */
	let form = $state.raw<Extract<PlanStep, { view: 'form' }> | null>(null);
	/** What the edited plan was when the form opened. */
	let edited = $state.raw<Plan | null>(null);
	/** Where the person wanted to go when the question came up. */
	let then: (() => void) | null = null;

	$effect(() => {
		const now = page.state.plan;
		untrack(() => {
			if (now?.view === 'form') {
				form ??= now;
				return;
			}
			if (form === null) return;
			if (!closing && editor?.edited()) {
				// The back gesture has closed the form already: put it back and ask.
				void pushState('', { ...page.state, plan: form }).then(() => ask(null));
				return;
			}
			form = edited = null;
		});
	});

	// Closing or reloading the browser tab with something typed.
	beforeNavigate((navigation) => {
		if (navigation.type === 'leave' && form !== null && !closing && editor?.edited())
			navigation.cancel();
	});

	function ask(next: (() => void) | null) {
		then = next;
		if (page.state.discardPlan !== true) void pushState('', { ...page.state, discardPlan: true });
	}
	const stay = () => {
		then = null;
		void back(1);
	};
	async function discard() {
		const next = then;
		then = null;
		closing = true;
		// To what lies below the form: the plan, or the page.
		await back(next ? depth() : 2);
		closing = false;
		next?.();
	}

	// On the desktop the page beside it stays usable: links, other rows and vehicles close it first.
	const open = $derived(step !== undefined);
	$effect(() => {
		if (!open) return;
		return hold((next) => {
			if (page.state.plan?.view === 'form' && editor?.edited()) ask(next);
			else void closeAll().then(next);
		});
	});

	function edit() {
		if (!plan || !step) return;
		edited = plan;
		void pushState('', {
			...page.state,
			plan: { view: 'form', vehicle: step.vehicle, id: plan.id, kind: plan.kind, below: 1 }
		});
	}

	async function saved(now: Plan) {
		await closeAll();
		toast.show({ text: m.plan_saved({ what: planTitle(now) }) });
		await plansChanged();
	}

	async function lost() {
		await closeAll();
		toast.show({ text: m.plan_gone_text(), ms: UNDO_MS });
		await plansChanged();
	}

	// ---- What can be done with it ----

	let busy = $state(false);
	let message = $state('');
	/** Sent, and the answer is not known: the same is sent again. */
	let attempt: CreateCost | null = null;
	/** An attempt to delete without an answer: "not there" then means that it arrived. */
	let unanswered: string | null = null;

	async function act(action: (plan: Plan, on: string) => Promise<void>) {
		if (busy || !plan || !step) return;
		busy = true;
		message = '';
		const [at, on] = [plan, step.vehicle];
		try {
			await action(at, on);
		} catch (caught) {
			const problem = failureOf(caught);
			const target = redirectFor(problem);
			if (target) {
				await goto(resolve(target), { invalidateAll: true });
				return;
			}
			message = planFailure(problem);
			if (problem.kind === 'problem' || problem.kind === 'validation') {
				// Refused: nothing of it is stored.
				attempt = null;
				// Changed, done or deleted elsewhere: show how it is now. The message stays.
				const text = message;
				await load(on, at.id);
				message = failure === null || !isGone(failure) ? text : '';
				void planList.load(on);
				if (onlyReads(problem)) void refreshAll();
			}
		} finally {
			busy = false;
		}
	}

	/** The row that had the focus may be gone with the plan: then the page's title gets it. */
	async function keepFocus() {
		await tick();
		if (document.activeElement !== null && document.activeElement !== document.body) return;
		const heading = document.querySelector<HTMLElement>('main h1');
		if (!heading) return;
		heading.tabIndex = -1;
		heading.focus({ preventScroll: true });
	}

	const doneFree = () =>
		act(async (at, on) => {
			// Whatever the version is now: the attempt itself may have moved the plan on.
			const same =
				attempt?.completes?.plan_id === at.id && attempt.occurred_at.startsWith(localDate());
			attempt = same && attempt ? attempt : doneWithout(at, new Date());
			const cost = await api.createCost(on, attempt);
			attempt = null;
			await closeAll();
			sayDone(on, at, cost);
			await plansChanged();
			await keepFocus();
		});

	/** The form for a cost takes the place of this sheet, filled in with what is known. */
	async function donePaid() {
		if (!plan || !step) return;
		const completing = { vehicle: step.vehicle, plan };
		const opener = planOpener();
		await closeAll();
		await openAdd(opener, 'cost', null, completing);
	}

	const putOff = (until: string | null) =>
		act(async (at, on) => {
			await api.snoozePlan(on, at.id, until);
			await closeAll();
			toast.show({
				text:
					until === null
						? m.plan_later_ended()
						: m.plan_later_saved({ date: dayText(until, localDate()) }),
				ms: UNDO_MS
			});
			await plansChanged();
		});

	const remove = () =>
		act(async (at, on) => {
			try {
				await api.deletePlan(on, at.id);
			} catch (caught) {
				const problem = failureOf(caught);
				const arrived = isGone(problem) && unanswered === at.id;
				if (problem.kind === 'network') unanswered = at.id;
				if (!arrived) throw caught;
			}
			unanswered = null;
			await closeAll();
			offerPlan(on, at);
			await plansChanged();
			await keepFocus();
		});

	const later = () => {
		if (step) void pushState('', { ...page.state, plan: { ...step, view: 'later' } as PlanStep });
	};

	// Another view in the same sheet: a screen reader starts at its title again.
	let sheet = $state<Sheet>();
	let viewed: string | undefined;
	$effect(() => {
		const view = step?.view;
		if (viewed !== undefined && view !== undefined && view !== viewed && view !== 'form')
			void tick().then(() => sheet?.focusTitle());
		viewed = view;
	});

	const title = $derived(
		shown?.view === 'later'
			? m.plan_later()
			: plan
				? planTitle(plan)
				: failure && isGone(failure)
					? m.plan_gone_title()
					: m.plan_due_label()
	);
	const formTitle = $derived(
		form?.kind === 'contract'
			? form.id === null
				? m.plan_new_contract()
				: m.plan_edit_contract()
			: form?.id == null
				? m.plan_new()
				: m.plan_edit()
	);
	const editing = $derived(form?.id == null ? null : (edited ?? plan));
</script>

<Sheet
	bind:this={sheet}
	open={looking && form === null}
	beside
	over
	{title}
	note={vehicle?.name}
	closeLabel={m.action_close()}
	onclose={() => void dismiss()}
	returnFocus={planOpener()}
>
	{#if plan && shown?.view === 'later'}
		<Later {plan} {busy} {message} onchoose={putOff} />
	{:else if plan}
		<PlanDetails
			{plan}
			{odometer}
			{writable}
			archived={isArchived(vehicle)}
			{busy}
			{message}
			enabled={me.costs_enabled !== false}
			onpaid={donePaid}
			ondone={doneFree}
			onlater={later}
			onagain={() => putOff(null)}
			onedit={edit}
			ondelete={remove}
		/>
	{:else if failure}
		<Notice tone={isGone(failure) ? 'info' : 'error'}>
			{isGone(failure) ? m.plan_gone_text() : failureMessage(failure)}
		</Notice>
		{#if !isGone(failure)}
			<Button
				variant="tinted"
				onclick={() => {
					if (step?.id) void load(step.vehicle, step.id);
				}}
			>
				{m.action_retry()}
			</Button>
		{/if}
	{:else}
		<p role="status">{m.plan_loading()}</p>
	{/if}
</Sheet>

<Sheet
	open={form !== null}
	beside
	over
	tall
	title={formTitle}
	note={vehicle?.name}
	closeLabel={desktop.current ? m.action_close() : m.action_cancel()}
	onclose={() => void dismiss()}
	returnFocus={planOpener()}
>
	{#if form && vehicle && (form.id === null || editing)}
		<PlanEditor
			bind:this={editor}
			plan={editing}
			kind={form.kind}
			{vehicle}
			onsaved={saved}
			ongone={lost}
			onleave={() => (closing = true)}
			oncancel={desktop.current ? () => void dismiss() : undefined}
		/>
	{:else}
		<Notice>{m.plan_gone_text()}</Notice>
	{/if}
</Sheet>

<Sheet
	open={page.state.discardPlan === true}
	title={m.stop_discard_title()}
	closeLabel={m.action_close()}
	onclose={stay}
>
	<p>{m.plan_discard_text()}</p>
	<Button variant="danger" onclick={discard}>{m.action_discard()}</Button>
	<Button variant="tinted" onclick={stay}>{m.stop_discard_stay()}</Button>
</Sheet>
