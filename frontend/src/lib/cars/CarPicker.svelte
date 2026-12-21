<script lang="ts">
	import { goto, refreshAll } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { api, failureOf, redirectFor, type Car } from '#lib/api/client.ts';
	import { failureMessage } from '#lib/api/messages.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { CarSheet } from '#lib/ui/index.ts';
	import { activeCar, carChoice } from './cars.ts';
	import { carSheet } from './sheet.svelte.ts';

	interface Props {
		cars: Car[] | null;
		defaultId: string | null | undefined;
	}

	let { cars, defaultId }: Props = $props();

	let busy = $state(false);
	let error = $state('');

	async function pick(id: string) {
		error = '';
		if (id === activeCar(cars, defaultId)?.id) {
			carSheet.close();
			return;
		}
		busy = true;
		try {
			await api.setDefaultCar(id);
			// Keeps page.state, so closing the sheet also takes its history entry away.
			await refreshAll();
			carSheet.close();
		} catch (caught) {
			const failure = failureOf(caught);
			const target = redirectFor(failure);
			if (target) await goto(resolve(target), { invalidateAll: true });
			else error = m.car_switch_failed({ reason: failureMessage(failure) });
		} finally {
			busy = false;
		}
	}

	/** To a car page: "Back" from there leads to the page the sheet was opened on. */
	function follow(event: MouseEvent, href: string) {
		if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
		event.preventDefault();
		// eslint-disable-next-line svelte/no-navigation-without-resolve -- resolved below
		carSheet.closeThen(() => void goto(href));
	}

	function close() {
		error = '';
		carSheet.close();
	}
</script>

<CarSheet
	open={carSheet.open}
	cars={(cars ?? []).map((car) => carChoice(car, defaultId))}
	activeId={activeCar(cars, defaultId)?.id ?? null}
	{busy}
	error={error || (cars === null ? m.cars_load_failed() : '')}
	texts={{
		title: m.car_choose(),
		close: m.action_close(),
		none: m.car_sheet_none(),
		add: m.car_add(),
		manage: m.car_manage()
	}}
	addHref={resolve('/cars/new')}
	manageHref={resolve('/cars')}
	onpick={pick}
	onlink={follow}
	onclose={close}
	returnFocus={carSheet.opener}
/>
