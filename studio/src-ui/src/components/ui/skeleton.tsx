import { type HTMLAttributes } from "react";

export function Skeleton({ className = "", style, ...props }: HTMLAttributes<HTMLDivElement>) {
  return (
    <div
      className={`animate-pulse rounded-[6px] ${className}`}
      style={{
        backgroundColor: "var(--color-bg-raised, #24211E)",
        ...style,
      }}
      aria-hidden="true"
      {...props}
    />
  );
}

export function SessionSkeleton() {
  return (
    <div className="flex flex-col gap-[4px] px-[8px] py-[8px]">
      {Array.from({ length: 6 }).map((_, i) => (
        <div key={i} className="flex items-center gap-[8px] h-[32px] px-[8px]">
          <Skeleton className="w-[14px] h-[14px] rounded-full shrink-0" />
          <Skeleton
            className="h-[12px] rounded-[4px]"
            style={{ width: `${60 + (i % 3) * 20}%` }}
          />
        </div>
      ))}
    </div>
  );
}

export function ChatSkeleton() {
  return (
    <div
      className="flex flex-col gap-[16px] mx-auto w-full py-[24px] px-[16px]"
      style={{ maxWidth: "760px" }}
    >
      {/* User message skeleton — right-aligned */}
      <div className="flex justify-end">
        <Skeleton className="h-[36px] rounded-[12px]" style={{ width: "45%" }} />
      </div>
      {/* Assistant message skeleton — left-aligned, multi-line */}
      <div className="flex flex-col gap-[8px]">
        <Skeleton className="h-[14px] rounded-[4px]" style={{ width: "80%" }} />
        <Skeleton className="h-[14px] rounded-[4px]" style={{ width: "65%" }} />
        <Skeleton className="h-[14px] rounded-[4px]" style={{ width: "40%" }} />
      </div>
      {/* User message */}
      <div className="flex justify-end">
        <Skeleton className="h-[36px] rounded-[12px]" style={{ width: "55%" }} />
      </div>
      {/* Assistant message */}
      <div className="flex flex-col gap-[8px]">
        <Skeleton className="h-[14px] rounded-[4px]" style={{ width: "70%" }} />
        <Skeleton className="h-[14px] rounded-[4px]" style={{ width: "50%" }} />
      </div>
    </div>
  );
}
