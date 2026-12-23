<script lang="ts">
	import type { FuelStop } from '#lib/api/client.ts';
	import { currencyDecimals } from '#lib/currency.ts';
	import { formatDecimals, formatNumber, formatWallTime } from '#lib/number.ts';
	import { m } from '#lib/paraglide/messages.js';
	import { Button } from '#lib/ui/index.ts';
	import type { StopProblem } from './answers.ts';

	/** What else can be done about a stop the server refused, besides correcting its fields. */
	interface Props {
		problem: StopProblem;
		/** What the server has under this ID. */
		stored: FuelStop | null;
		busy: boolean;
		onkeep: (stored: FuelStop) => void;
		onnew: () => void;
		/** Left out where the vehicle is chosen in the form itself. */
		onvehicle?: (event: MouseEvent & { currentTarget: HTMLElement }) => void;
	}

	let { problem, stored, busy, onkeep, onnew, onvehicle }: Props = $props();
</script>

{#if problem === 'exists' && stored}
	<p>
		{m.stop_exists_stored({
			litres: formatNumber(stored.volume_l),
			amount: `${formatDecimals(stored.paid_total, currencyDecimals(stored.currency))} ${stored.currency}`,
			date: formatWallTime(stored.occurred_at)
		})}
	</p>
	<div class="row">
		<Button type="submit" disabled={busy}>{m.stop_exists_use_mine()}</Button>
		<Button variant="outline" onclick={() => onkeep(stored)} disabled={busy}>
			{m.stop_exists_keep()}
		</Button>
	</div>
{:else if problem === 'deleted' || problem === 'taken'}
	<div class="row">
		<Button onclick={onnew} disabled={busy}>{m.stop_save_as_new()}</Button>
	</div>
{:else if problem === 'access' && onvehicle}
	<div class="row"><Button onclick={onvehicle}>{m.vehicle_choose()}</Button></div>
{/if}

<style>
	.row {
		display: flex;
		flex-wrap: wrap;
		gap: var(--space-3);
		margin-bottom: var(--space-4);
	}
	p {
		margin-bottom: var(--space-3);
	}
</style>
