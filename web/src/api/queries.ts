import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "./client";

export function useClientConfig() {
  return useQuery({ queryKey: ["config"], queryFn: api.config });
}

export function useBooks() {
  return useQuery({ queryKey: ["books"], queryFn: api.books });
}

export function useImportBook() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: api.importBook,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ["books"] }),
  });
}

export function useDeleteBook() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: api.deleteBook,
    onSuccess: () => queryClient.invalidateQueries({ queryKey: ["books"] }),
  });
}

export function useSearch(query: string) {
  return useQuery({
    queryKey: ["search", query],
    queryFn: () => api.search(query),
    enabled: query.length > 0,
  });
}

export function useSettings() {
  return useQuery({ queryKey: ["settings"], queryFn: api.settings });
}

export function useSaveSettings() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: api.saveSettings,
    onSuccess: (settings) => {
      queryClient.setQueryData(["settings"], settings);
      void queryClient.invalidateQueries({ queryKey: ["stats"] });
    },
  });
}

export function useReadingStats(from: string, to: string) {
  return useQuery({
    queryKey: ["stats", from, to],
    queryFn: () => api.stats(from, to),
  });
}
