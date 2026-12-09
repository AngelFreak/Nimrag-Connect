import { keepPreviousData, useQuery } from '@tanstack/react-query';
import { api } from '../../api/client';
import type { BatteryResponse } from '../../api/generated/BatteryResponse';

/** The watch battery over local dates `from..=to` (GET /api/watch/battery). */
export function useBattery(from: string, to: string) {
  return useQuery({
    queryKey: ['watch', 'battery', from, to],
    queryFn: ({ signal }) => api.get<BatteryResponse>(`/api/watch/battery?from=${from}&to=${to}`, { signal }),
    placeholderData: keepPreviousData,
  });
}
