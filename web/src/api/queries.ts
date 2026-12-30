import { useQuery } from "@tanstack/react-query";
import { api } from "./client";

export function useClientConfig() {
  return useQuery({ queryKey: ["config"], queryFn: api.config });
}
